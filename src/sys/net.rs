//! Açık TCP bağlantıları: hangi program, hangi ülkeye bağlı.
//!
//! Windows'un bağlantı tablosu okunur; adresler yalnızca gömülü tabloda aranır.

use super::geo::Geo;
use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr};

#[link(name = "iphlpapi")]
extern "system" {
    fn GetExtendedTcpTable(table: *mut c_void, size: *mut u32, order: i32, af: u32, class: u32, reserved: u32) -> u32;
}

const AF_INET: u32 = 2;
const AF_INET6: u32 = 23;
const TCP_TABLE_OWNER_PID_CONNECTIONS: u32 = 4;
const STATE_ESTABLISHED: u32 = 5;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

pub struct Conn {
    pub pid: u32,
    /// Ülke kodu (bkz. `Geo::v4`).
    pub code: u16,
    /// Bağlantının değişmeyen kimliği: yenileri ayırt etmek için.
    pub key: u64,
}

fn raw_table(af: u32) -> Vec<u8> {
    let mut size: u32 = 0;
    // İlk çağrı yalnızca gereken boyutu öğrenmek içindir.
    unsafe { GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, af, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
    for _ in 0..4 {
        // Tablo iki çağrı arasında büyüyebilir: biraz pay bırak.
        let mut buf = vec![0u8; size as usize + 2048];
        let mut len = buf.len() as u32;
        let r = unsafe { GetExtendedTcpTable(buf.as_mut_ptr() as *mut c_void, &mut len, 0, af, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
        if r == 0 {
            return buf;
        }
        if r != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
        size = len;
    }
    Vec::new()
}

fn u32_ne(b: &[u8], o: usize) -> u32 {
    u32::from_ne_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn fnv(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for p in parts {
        for b in *p {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// Kurulmuş, dışarıya giden bütün TCP bağlantıları.
pub fn connections(geo: &Geo) -> Vec<Conn> {
    let mut out = Vec::new();

    // IPv4 satırı (24 bayt): durum, yerel adres, yerel kapı, uzak adres, uzak kapı, süreç.
    let t = raw_table(AF_INET);
    if t.len() >= 4 {
        let n = u32_ne(&t, 0) as usize;
        for i in 0..n {
            let o = 4 + i * 24;
            if o + 24 > t.len() {
                break;
            }
            if u32_ne(&t, o) != STATE_ESTABLISHED {
                continue;
            }
            let remote = Ipv4Addr::new(t[o + 12], t[o + 13], t[o + 14], t[o + 15]);
            let Some(code) = geo.v4(remote) else { continue };
            let pid = u32_ne(&t, o + 20);
            out.push(Conn { pid, code, key: fnv(&[&[4], &t[o + 8..o + 10], &t[o + 12..o + 18]]) });
        }
    }

    // IPv6 satırı (56 bayt): yerel adres[16], kapsam, yerel kapı, uzak adres[16], kapsam, uzak kapı, durum, süreç.
    let t = raw_table(AF_INET6);
    if t.len() >= 4 {
        let n = u32_ne(&t, 0) as usize;
        for i in 0..n {
            let o = 4 + i * 56;
            if o + 56 > t.len() {
                break;
            }
            if u32_ne(&t, o + 48) != STATE_ESTABLISHED {
                continue;
            }
            let mut a = [0u8; 16];
            a.copy_from_slice(&t[o + 24..o + 40]);
            let Some(code) = geo.v6(Ipv6Addr::from(a)) else { continue };
            let pid = u32_ne(&t, o + 52);
            out.push(Conn { pid, code, key: fnv(&[&[6], &t[o + 20..o + 22], &t[o + 24..o + 40], &t[o + 44..o + 46]]) });
        }
    }
    out
}
