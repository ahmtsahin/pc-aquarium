//! Küçük bir D-Bus istemcisi: oturum veri yoluna bağlanır, ileti gönderir ve alır.
//!
//! Sistem tepsisi simgesi (bkz. `tray`) D-Bus üstünden çalışır. Gereken, birkaç ileti türünü
//! yazıp okumaktan ibarettir; bunun için bir kitaplık eklemek yerine iletişim kuralının kendisi
//! burada, standart kitaplıkla yazılmıştır. Gönderilen iletiler küçük uçludur (little-endian);
//! gelenlerde iki bayt sırası da okunur.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub const CALL: u8 = 1;
pub const RETURN: u8 = 2;
pub const ERROR: u8 = 3;
pub const SIGNAL: u8 = 4;

/// Veri yolunun kendisi: adlar ve eşleştirme kuralları ona sorulur.
pub const BUS: &str = "org.freedesktop.DBus";
pub const BUS_PATH: &str = "/org/freedesktop/DBus";

/// İletişim kuralının üst sınırı: bir ileti 128 MB'ı geçemez.
const MAX_MESSAGE: usize = 1 << 27;

// ---------------------------------------------------------------------------
// Yazma
// ---------------------------------------------------------------------------

/// İleti gövdesi yazıcısı. Her değer kendi boyutunun katına hizalanır; hizalama gövdenin başına
/// göredir (gövde iletide hep 8'in katında başlar).
#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    fn pad(&mut self, to: usize) {
        while self.buf.len() % to != 0 {
            self.buf.push(0);
        }
    }

    pub fn byte(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn u32(&mut self, v: u32) {
        self.pad(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i32(&mut self, v: i32) {
        self.u32(v as u32);
    }

    pub fn boolean(&mut self, v: bool) {
        self.u32(v as u32);
    }

    /// Dize ya da nesne yolu.
    pub fn string(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }

    pub fn signature(&mut self, s: &str) {
        self.buf.push(s.len() as u8);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }

    /// Dizi. `align`, öğe türünün hizasıdır: yapı ve sözlük girdisi 8, dize ve sayı 4, bayt ve
    /// değişken türlü değer 1.
    pub fn array(&mut self, align: usize, fill: impl FnOnce(&mut Writer)) {
        self.pad(4);
        let at = self.buf.len();
        self.buf.extend_from_slice(&[0; 4]);
        self.pad(align);
        let start = self.buf.len();
        fill(self);
        let len = (self.buf.len() - start) as u32;
        self.buf[at..at + 4].copy_from_slice(&len.to_le_bytes());
    }

    /// Yapı ya da sözlük girdisi.
    pub fn record(&mut self, fill: impl FnOnce(&mut Writer)) {
        self.pad(8);
        fill(self);
    }

    /// Değişken türlü değer: önce türü, sonra kendisi.
    pub fn variant(&mut self, signature: &str, fill: impl FnOnce(&mut Writer)) {
        self.signature(signature);
        fill(self);
    }
}

// ---------------------------------------------------------------------------
// Okuma
// ---------------------------------------------------------------------------

/// İleti gövdesi okuyucusu. Sınırın dışına çıkan her okuma `None` döndürür.
pub struct Reader<'a> {
    buf: &'a [u8],
    pub at: usize,
    little: bool,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8], little: bool) -> Reader<'a> {
        Reader { buf, at: 0, little }
    }

    pub fn pad(&mut self, to: usize) {
        self.at = self.at.div_ceil(to) * to;
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let slice = self.buf.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    pub fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.pad(4);
        let b = self.take(4)?;
        let b = [b[0], b[1], b[2], b[3]];
        Some(if self.little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }

    pub fn string(&mut self) -> Option<&'a str> {
        let n = self.u32()? as usize;
        let s = self.take(n)?;
        self.take(1)?;
        std::str::from_utf8(s).ok()
    }

    pub fn signature(&mut self) -> Option<&'a str> {
        let n = self.byte()? as usize;
        let s = self.take(n)?;
        self.take(1)?;
        std::str::from_utf8(s).ok()
    }

    /// Bir diziye girer ve bittiği yeri döndürür: öğeler `at` oraya varana dek okunur.
    pub fn array(&mut self, align: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        self.pad(align);
        let end = self.at.checked_add(n)?;
        (end <= self.buf.len()).then_some(end)
    }

    /// Türü imzanın başında yazan değeri atlar; imzanın kalanını döndürür.
    pub fn skip<'s>(&mut self, signature: &'s str) -> Option<&'s str> {
        let (one, rest) = split_one(signature)?;
        match one.as_bytes()[0] {
            b'y' => {
                self.take(1)?;
            }
            b'b' | b'i' | b'u' | b'h' => {
                self.u32()?;
            }
            b'n' | b'q' => {
                self.pad(2);
                self.take(2)?;
            }
            b'x' | b't' | b'd' => {
                self.pad(8);
                self.take(8)?;
            }
            b's' | b'o' => {
                self.string()?;
            }
            b'g' => {
                self.signature()?;
            }
            b'v' => {
                let mut inner = self.signature()?;
                while !inner.is_empty() {
                    inner = self.skip(inner)?;
                }
            }
            b'a' => {
                // Uzunluğu baştan bilinir: içine girmeden geçilir.
                self.at = self.array(alignment(&one[1..]))?;
            }
            b'(' | b'{' => {
                self.pad(8);
                let mut inner = &one[1..one.len() - 1];
                while !inner.is_empty() {
                    inner = self.skip(inner)?;
                }
            }
            _ => return None,
        }
        Some(rest)
    }
}

/// İmzanın başındaki tek tam tür ve kalanı: "a{sv}i" → ("a{sv}", "i").
fn split_one(signature: &str) -> Option<(&str, &str)> {
    let bytes = signature.as_bytes();
    let end = match *bytes.first()? {
        b'a' => 1 + split_one(&signature[1..])?.0.len(),
        open @ (b'(' | b'{') => {
            let close = if open == b'(' { b')' } else { b'}' };
            let mut depth = 0usize;
            let mut end = None;
            for (i, c) in bytes.iter().enumerate() {
                if *c == open {
                    depth += 1;
                } else if *c == close {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i + 1);
                        break;
                    }
                }
            }
            end?
        }
        _ => 1,
    };
    Some(signature.split_at(end))
}

/// Bir türün hizası (bayt).
fn alignment(signature: &str) -> usize {
    match signature.as_bytes().first() {
        Some(b'y' | b'g' | b'v') => 1,
        Some(b'n' | b'q') => 2,
        Some(b'x' | b't' | b'd' | b'(' | b'{') => 8,
        _ => 4,
    }
}

// ---------------------------------------------------------------------------
// İleti
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub struct Message {
    pub kind: u8,
    pub serial: u32,
    /// Yanıtladığı iletinin numarası (yanıt ve hatalarda).
    pub reply_to: u32,
    /// Gönderen yanıt beklemiyor.
    pub no_reply: bool,
    pub path: String,
    pub interface: String,
    pub member: String,
    /// Hatanın adı (hata iletilerinde).
    pub error: String,
    pub destination: String,
    pub sender: String,
    pub signature: String,
    pub body: Vec<u8>,
    pub little: bool,
}

impl Message {
    pub fn reader(&self) -> Reader<'_> {
        Reader::new(&self.body, self.little)
    }

    /// Hata iletisinin metni (gövdesindeki ilk dize).
    pub fn error_text(&self) -> String {
        let text = if self.signature.starts_with('s') { self.reader().string().unwrap_or("") } else { "" };
        format!("{} {}", self.error, text).trim().to_string()
    }

    /// İletiyi baytlara döker: 12 baytlık sabit başlık, alanlar, 8'e tamamlama, gövde.
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.buf.extend_from_slice(&[b'l', self.kind, self.no_reply as u8, 1]);
        w.u32(self.body.len() as u32);
        w.u32(self.serial);
        w.array(8, |w| {
            let text = |w: &mut Writer, code: u8, kind: &str, value: &str| {
                if !value.is_empty() {
                    w.record(|w| {
                        w.byte(code);
                        w.variant(kind, |w| if kind == "g" { w.signature(value) } else { w.string(value) });
                    });
                }
            };
            text(w, 1, "o", &self.path);
            text(w, 2, "s", &self.interface);
            text(w, 3, "s", &self.member);
            text(w, 4, "s", &self.error);
            if self.reply_to != 0 {
                w.record(|w| {
                    w.byte(5);
                    w.variant("u", |w| w.u32(self.reply_to));
                });
            }
            text(w, 6, "s", &self.destination);
            text(w, 8, "g", &self.signature);
        });
        w.pad(8);
        w.buf.extend_from_slice(&self.body);
        w.buf
    }

    /// Baytların başındaki iletiyi çözer: (ileti, kapladığı bayt). İleti henüz tam gelmediyse
    /// `Ok(None)`, bozuksa hata.
    pub fn decode(buf: &[u8]) -> Result<Option<(Message, usize)>, String> {
        let bad = || "D-Bus: malformed message".to_string();
        if buf.len() < 16 {
            return Ok(None);
        }
        let little = match buf[0] {
            b'l' => true,
            b'B' => false,
            _ => return Err(bad()),
        };
        let word = |at: usize| {
            let b = [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]];
            (if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) as usize
        };
        let (body_len, fields_len) = (word(4), word(12));
        if body_len > MAX_MESSAGE || fields_len > MAX_MESSAGE {
            return Err(bad());
        }
        let fields_end = 16 + fields_len;
        let body_at = fields_end.div_ceil(8) * 8;
        let total = body_at + body_len;
        if buf.len() < total {
            return Ok(None);
        }
        let mut m = Message { kind: buf[1], no_reply: buf[2] & 1 != 0, serial: word(8) as u32, little, body: buf[body_at..total].to_vec(), ..Message::default() };
        let mut r = Reader::new(&buf[..fields_end], little);
        r.at = 16;
        loop {
            r.pad(8);
            if r.at >= fields_end {
                break;
            }
            let code = r.byte().ok_or_else(bad)?;
            let kind = r.signature().ok_or_else(bad)?;
            let text = |r: &mut Reader| r.string().map(|s| s.to_string()).ok_or_else(bad);
            match (code, kind) {
                (1, "o") => m.path = text(&mut r)?,
                (2, "s") => m.interface = text(&mut r)?,
                (3, "s") => m.member = text(&mut r)?,
                (4, "s") => m.error = text(&mut r)?,
                (5, "u") => m.reply_to = r.u32().ok_or_else(bad)?,
                (6, "s") => m.destination = text(&mut r)?,
                (7, "s") => m.sender = text(&mut r)?,
                (8, "g") => m.signature = r.signature().ok_or_else(bad)?.to_string(),
                // Bilinmeyen alanlar atlanır.
                (_, mut kind) => {
                    while !kind.is_empty() {
                        kind = r.skip(kind).ok_or_else(bad)?;
                    }
                }
            }
        }
        Ok(Some((m, total)))
    }
}

// ---------------------------------------------------------------------------
// Bağlantı
// ---------------------------------------------------------------------------

/// Oturum veri yoluna açık bir bağlantı.
pub struct Bus {
    stream: UnixStream,
    /// Soketten gelip henüz iletiye dönüşmemiş baytlar.
    pending: Vec<u8>,
    /// Bir yanıt beklenirken gelen öteki iletiler.
    queue: VecDeque<Message>,
    serial: u32,
    /// Veri yolunun bu bağlantıya verdiği ad (":1.42").
    pub name: String,
}

/// Adresteki `%XX` kaçışlarını çözer.
fn unescape(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = if bytes[i] == b'%' { value.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) } else { None };
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    out
}

/// Bir veri yolu adresinin gösterdiği soket: dosya yolu ya da (`true` ise) soyut ad.
fn socket_of(address: &str) -> Option<(Vec<u8>, bool)> {
    let rest = address.trim().strip_prefix("unix:")?;
    for part in rest.split(',') {
        match part.split_once('=') {
            Some(("path", v)) => return Some((unescape(v), false)),
            Some(("abstract", v)) => return Some((unescape(v), true)),
            _ => {}
        }
    }
    None
}

fn connect() -> Result<UnixStream, String> {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::ffi::OsStrExt;
    let listed = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    // Adres verilmemişse oturumun olağan yeri denenir.
    let fallback = std::env::var("XDG_RUNTIME_DIR").map(|d| format!("unix:path={d}/bus")).unwrap_or_default();
    for address in listed.split(';').chain([fallback.as_str()]) {
        let Some((name, is_abstract)) = socket_of(address) else { continue };
        let stream = if is_abstract { std::os::unix::net::SocketAddr::from_abstract_name(&name).and_then(|a| UnixStream::connect_addr(&a)) } else { UnixStream::connect(std::ffi::OsStr::from_bytes(&name)) };
        if let Ok(stream) = stream {
            return Ok(stream);
        }
    }
    Err(crate::sys::tr("oturum veri yolu bulunamadı", "no session bus was found").to_string())
}

impl Bus {
    /// Kimliği kabul edilmiş, iletileşmeye hazır bir soketin üstündeki bağlantı.
    pub(super) fn over(stream: UnixStream) -> Bus {
        Bus { stream, pending: Vec::new(), queue: VecDeque::new(), serial: 0, name: String::new() }
    }

    /// Oturum veri yoluna bağlanır ve kendini tanıtır.
    pub fn session() -> Result<Bus, String> {
        let mut stream = connect()?;
        // Kimlik: bağlanan sürecin kullanıcısı (soketin karşı ucu bunu çekirdekten doğrular).
        let uid: String = unsafe { libc::geteuid() }.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        let io = |e: std::io::Error| e.to_string();
        stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(io)?;
        stream.write_all(format!("\0AUTH EXTERNAL {uid}\r\n").as_bytes()).map_err(io)?;
        let mut line = Vec::new();
        let mut one = [0u8; 1];
        while !line.ends_with(b"\r\n") && line.len() < 512 {
            if stream.read(&mut one).map_err(io)? == 0 {
                break;
            }
            line.push(one[0]);
        }
        if !line.starts_with(b"OK") {
            return Err(crate::sys::tr("oturum veri yolu kimliği kabul etmedi", "the session bus rejected the login").to_string());
        }
        stream.write_all(b"BEGIN\r\n").map_err(io)?;
        let mut bus = Bus::over(stream);
        let hello = bus.call(BUS, BUS_PATH, BUS, "Hello", "", Vec::new())?;
        bus.name = hello.reader().string().unwrap_or("").to_string();
        Ok(bus)
    }

    /// Soketin ikinci bir tutamağı: başka bir iş parçacığı bununla bağlantıyı kapatıp bekleyen
    /// okumayı sonlandırabilir.
    pub fn closer(&self) -> Option<UnixStream> {
        self.stream.try_clone().ok()
    }

    fn send(&mut self, mut m: Message) -> Result<u32, String> {
        self.serial = self.serial.wrapping_add(1).max(1);
        m.serial = self.serial;
        self.stream.write_all(&m.encode()).map_err(|e| e.to_string())?;
        Ok(m.serial)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Message>, String> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some((m, used)) = Message::decode(&self.pending)? {
                self.pending.drain(..used);
                return Ok(Some(m));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1)))).map_err(|e| e.to_string())?;
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err("D-Bus: connection closed".to_string()),
                Ok(n) => self.pending.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Sıradaki ileti; `wait` süresince gelmezse `None`.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Message>, String> {
        match self.queue.pop_front() {
            Some(m) => Ok(Some(m)),
            None => self.read(wait),
        }
    }

    /// Bir yöntemi çağırır ve yanıtını bekler. Bu sırada gelen öteki iletiler sıraya konur.
    pub fn call(&mut self, destination: &str, path: &str, interface: &str, member: &str, signature: &str, body: Vec<u8>) -> Result<Message, String> {
        self.call_within(Duration::from_secs(5), destination, path, interface, member, signature, body)
    }

    /// `call` gibi, ama yanıt en çok `wait` kadar beklenir.
    #[allow(clippy::too_many_arguments)]
    pub fn call_within(&mut self, wait: Duration, destination: &str, path: &str, interface: &str, member: &str, signature: &str, body: Vec<u8>) -> Result<Message, String> {
        let serial = self.send(Message { kind: CALL, destination: destination.into(), path: path.into(), interface: interface.into(), member: member.into(), signature: signature.into(), body, ..Message::default() })?;
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(m) = self.read(left)? else { return Err(format!("D-Bus: no reply to {member}")) };
            if m.reply_to == serial && m.kind == RETURN {
                return Ok(m);
            }
            if m.reply_to == serial && m.kind == ERROR {
                return Err(m.error_text());
            }
            self.queue.push_back(m);
        }
    }

    /// Gelen bir çağrıyı yanıtlar (çağıran yanıt beklemiyorsa hiçbir şey göndermez).
    pub fn reply(&mut self, to: &Message, signature: &str, body: Vec<u8>) -> Result<(), String> {
        if to.no_reply {
            return Ok(());
        }
        self.send(Message { kind: RETURN, reply_to: to.serial, destination: to.sender.clone(), signature: signature.into(), body, ..Message::default() }).map(|_| ())
    }

    /// Gelen bir çağrıyı hatayla yanıtlar.
    pub fn fail(&mut self, to: &Message, error: &str, text: &str) -> Result<(), String> {
        if to.no_reply {
            return Ok(());
        }
        let mut w = Writer::new();
        w.string(text);
        self.send(Message { kind: ERROR, reply_to: to.serial, destination: to.sender.clone(), error: error.into(), signature: "s".into(), body: w.buf, ..Message::default() }).map(|_| ())
    }

    /// Bir sinyal yayar.
    pub fn emit(&mut self, path: &str, interface: &str, member: &str, signature: &str, body: Vec<u8>) -> Result<(), String> {
        self.send(Message { kind: SIGNAL, path: path.into(), interface: interface.into(), member: member.into(), signature: signature.into(), body, ..Message::default() }).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_aligned_as_the_protocol_demands() {
        let mut w = Writer::new();
        w.byte(7);
        w.u32(0x01020304);
        // Bayttan sonra üç bayt dolgu, sonra sayı.
        assert_eq!(w.buf, [7, 0, 0, 0, 4, 3, 2, 1]);
        w.string("ab");
        assert_eq!(&w.buf[8..], [2, 0, 0, 0, b'a', b'b', 0]);
        // Yapı 8'in katında başlar; dizinin uzunluğu, ilk öğeden önceki dolguyu saymaz.
        w.array(8, |w| {
            w.record(|w| {
                w.byte(1);
                w.variant("u", |w| w.u32(9));
            })
        });
        assert_eq!(&w.buf[15..], [0, 8, 0, 0, 0, 0, 0, 0, 0, 1, 1, b'u', 0, 9, 0, 0, 0]);
    }

    #[test]
    fn nested_values_can_be_skipped() {
        assert_eq!(split_one("a{sv}i"), Some(("a{sv}", "i")));
        assert_eq!(split_one("(ia{sv}av)s"), Some(("(ia{sv}av)", "s")));
        assert_eq!(split_one("aai"), Some(("aai", "")));
        assert_eq!(split_one("(i"), None);
        assert_eq!(split_one(""), None);
        // Olay grubu: a(isvu). İçindeki değişken türlü değer atlanıp sonraki alan okunabilmeli.
        let mut w = Writer::new();
        w.array(8, |w| {
            for (id, data) in [(3, "bir"), (9, "iki")] {
                w.record(|w| {
                    w.i32(id);
                    w.string("clicked");
                    w.variant("as", |w| w.array(4, |w| w.string(data)));
                    w.u32(77);
                });
            }
        });
        w.string("son");
        let mut r = Reader::new(&w.buf, true);
        let end = r.array(8).unwrap();
        let mut seen = Vec::new();
        while r.at < end {
            r.pad(8);
            let id = r.i32().unwrap();
            assert_eq!(r.string(), Some("clicked"));
            assert_eq!(r.skip("v"), Some(""));
            assert_eq!(r.u32(), Some(77));
            seen.push(id);
        }
        assert_eq!(seen, [3, 9]);
        assert_eq!(r.string(), Some("son"));
        // Baştan, tek seferde de atlanabilir.
        let mut r = Reader::new(&w.buf, true);
        assert_eq!(r.skip("a(isvu)s"), Some("s"));
        assert_eq!(r.string(), Some("son"));
        // Yarım kalmış veri hata verir, taşmaz.
        assert_eq!(Reader::new(&w.buf[..10], true).skip("a(isvu)"), None);
    }

    #[test]
    fn a_message_survives_a_round_trip() {
        let mut body = Writer::new();
        body.string("org.kde.StatusNotifierItem");
        body.string("IconName");
        let sent = Message { kind: CALL, serial: 12, path: "/StatusNotifierItem".into(), interface: "org.freedesktop.DBus.Properties".into(), member: "Get".into(), destination: ":1.7".into(), signature: "ss".into(), body: body.buf, ..Message::default() };
        let bytes = sent.encode();
        // Başlık 8'in katına tamamlanır, gövde ondan sonra gelir.
        assert_eq!(bytes[0], b'l');
        assert_eq!((bytes.len() - sent.body.len()) % 8, 0);
        // Eksik gelen ileti beklenir; tamamı gelince çözülür ve arkasındaki baytlara dokunulmaz.
        assert!(Message::decode(&bytes[..bytes.len() - 1]).unwrap().is_none());
        let mut more = bytes.clone();
        more.extend_from_slice(b"l\x04");
        let (got, used) = Message::decode(&more).unwrap().unwrap();
        assert_eq!(used, bytes.len());
        assert_eq!((got.kind, got.serial, got.path.as_str(), got.member.as_str(), got.destination.as_str(), got.signature.as_str()), (CALL, 12, "/StatusNotifierItem", "Get", ":1.7", "ss"));
        let mut r = got.reader();
        assert_eq!((r.string(), r.string()), (Some("org.kde.StatusNotifierItem"), Some("IconName")));
        // Yanıt numarası ve hata adı da taşınır.
        let reply = Message { kind: ERROR, serial: 13, reply_to: 12, error: "org.freedesktop.DBus.Error.UnknownMethod".into(), ..Message::default() };
        let (got, _) = Message::decode(&reply.encode()).unwrap().unwrap();
        assert_eq!((got.reply_to, got.error.as_str(), got.body.len()), (12, "org.freedesktop.DBus.Error.UnknownMethod", 0));
        assert!(Message::decode(b"x000000000000000").is_err());
    }

    #[test]
    fn big_endian_messages_are_read_too() {
        // Büyük uçlu bir sinyal: yol "/a", üye "B", gövdede 0x01020304.
        let mut bytes = vec![b'B', SIGNAL, 0, 1, 0, 0, 0, 4, 0, 0, 0, 5];
        let fields: &[u8] = &[1, 1, b'o', 0, 0, 0, 0, 2, b'/', b'a', 0, 0, 0, 0, 0, 0, 3, 1, b's', 0, 0, 0, 0, 1, b'B', 0];
        bytes.extend_from_slice(&(fields.len() as u32).to_be_bytes());
        bytes.extend_from_slice(fields);
        while bytes.len() % 8 != 0 {
            bytes.push(0);
        }
        bytes.extend_from_slice(&[1, 2, 3, 4]);
        let (m, used) = Message::decode(&bytes).unwrap().unwrap();
        assert_eq!(used, bytes.len());
        assert_eq!((m.kind, m.serial, m.path.as_str(), m.member.as_str()), (SIGNAL, 5, "/a", "B"));
        assert_eq!(m.reader().u32(), Some(0x01020304));
    }

    #[test]
    fn bus_addresses_are_understood() {
        assert_eq!(socket_of("unix:path=/run/user/1000/bus"), Some((b"/run/user/1000/bus".to_vec(), false)));
        assert_eq!(socket_of("unix:abstract=/tmp/dbus-Ab%20c,guid=0123"), Some((b"/tmp/dbus-Ab c".to_vec(), true)));
        assert_eq!(socket_of("unix:guid=0123,path=/tmp/x"), Some((b"/tmp/x".to_vec(), false)));
        assert_eq!(socket_of("tcp:host=localhost,port=1234"), None);
        assert_eq!(socket_of(""), None);
    }
}
