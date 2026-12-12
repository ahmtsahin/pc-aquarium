//! DB-IP "IP to Country Lite" CSV dosyasını akvaryumun içine gömülen küçük ikili tabloya çevirir.
//!
//! Kullanım: cargo run --release --bin geoprep -- <dbip-country-lite-YYYY-MM.csv> assets/ipcountry.bin
//!
//! Çıktı biçimi (hepsi little-endian):
//!   "IPC1" | n4: u32 | n6: u32 | etiket: [u8; 8] (örn. "2026-12\0")
//!   n4 × u32  (IPv4 aralık başlangıçları, artan)
//!   n4 × u16  (ülke kodu: iki ASCII harf, bilinmiyorsa 0)
//!   n6 × u64  (IPv6 aralık başlangıcının üst 64 biti, artan)
//!   n6 × u16
//! Arama: adresten küçük-eşit en büyük başlangıcı ikili aramayla bul.

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::net::{Ipv4Addr, Ipv6Addr};

/// İletiler Windows'un görüntüleme diline uyar: Türkçeyse Türkçe, değilse İngilizce.
fn turkish() -> bool {
    #[cfg(windows)]
    {
        (unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff) == 0x1f
    }
    #[cfg(not(windows))]
    {
        std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LANG"))
            .map(|v| v.to_lowercase().starts_with("tr"))
            .unwrap_or(false)
    }
}

fn say<'a>(tr: &'a str, en: &'a str) -> &'a str {
    if turkish() {
        tr
    } else {
        en
    }
}

fn cc_code(s: &str) -> u16 {
    let b = s.trim().as_bytes();
    if b.len() == 2 && b[0].is_ascii_uppercase() && b[1].is_ascii_uppercase() && b != b"ZZ" {
        ((b[0] as u16) << 8) | b[1] as u16
    } else {
        0
    }
}

/// (başlangıç, bitiş, ülke) aralıklarını sıralı sınır listesine çevirir; boşlukları 0 ile doldurur,
/// art arda gelen aynı ülkeleri birleştirir.
fn compact<T>(mut ranges: Vec<(T, T, u16)>, next: impl Fn(T) -> Option<T>) -> Vec<(T, u16)>
where
    T: Copy + Ord,
{
    ranges.sort_by_key(|r| r.0);
    let mut out: Vec<(T, u16)> = Vec::with_capacity(ranges.len());
    let mut prev_end: Option<T> = None;
    for (start, end, cc) in ranges {
        if let Some(pe) = prev_end {
            if start <= pe {
                // Üst üste binen ya da /64'ten ince aralık: öncekini koru.
                if end <= pe {
                    continue;
                }
            } else if let Some(gap_start) = next(pe) {
                if gap_start < start && out.last().map(|l| l.1) != Some(0) {
                    out.push((gap_start, 0));
                }
            }
        }
        if out.last().map(|l| l.1) != Some(cc) {
            if out.last().map(|l| l.0) == Some(start) {
                out.pop();
            }
            out.push((start, cc));
        }
        prev_end = Some(match prev_end {
            Some(pe) if pe > end => pe,
            _ => end,
        });
    }
    out
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("{}", say("kullanım: geoprep <girdi.csv> <çıktı.bin> [etiket]", "usage: geoprep <input.csv> <output.bin> [label]"));
        std::process::exit(2);
    }
    let label = args.get(3).cloned().unwrap_or_else(|| {
        // Dosya adından "2026-12" gibi bir etiket çıkar.
        let name = std::path::Path::new(&args[1])
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let digits: String = name
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        digits.trim_matches('-').to_string()
    });

    let reader = BufReader::new(File::open(&args[1]).expect(say("girdi açılamadı", "could not open the input file")));
    let mut v4: Vec<(u32, u32, u16)> = Vec::new();
    let mut v6: Vec<(u64, u64, u16)> = Vec::new();
    let mut bad = 0usize;
    for line in reader.lines() {
        let line = line.expect(say("okuma hatası", "read error"));
        let mut it = line.split(',');
        let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) else {
            bad += 1;
            continue;
        };
        let cc = cc_code(c);
        if a.contains(':') {
            match (a.parse::<Ipv6Addr>(), b.parse::<Ipv6Addr>()) {
                (Ok(s), Ok(e)) => {
                    let s = (u128::from(s) >> 64) as u64;
                    let e = (u128::from(e) >> 64) as u64;
                    v6.push((s, e, cc));
                }
                _ => bad += 1,
            }
        } else {
            match (a.parse::<Ipv4Addr>(), b.parse::<Ipv4Addr>()) {
                (Ok(s), Ok(e)) => v4.push((u32::from(s), u32::from(e), cc)),
                _ => bad += 1,
            }
        }
    }
    let (n4_in, n6_in) = (v4.len(), v6.len());
    let t4 = compact(v4, |x: u32| x.checked_add(1));
    let t6 = compact(v6, |x: u64| x.checked_add(1));

    let mut w = BufWriter::new(File::create(&args[2]).expect(say("çıktı oluşturulamadı", "could not create the output file")));
    w.write_all(b"IPC1").unwrap();
    w.write_all(&(t4.len() as u32).to_le_bytes()).unwrap();
    w.write_all(&(t6.len() as u32).to_le_bytes()).unwrap();
    let mut tag = [0u8; 8];
    for (i, b) in label.bytes().take(8).enumerate() {
        tag[i] = b;
    }
    w.write_all(&tag).unwrap();
    for (s, _) in &t4 {
        w.write_all(&s.to_le_bytes()).unwrap();
    }
    for (_, c) in &t4 {
        w.write_all(&c.to_le_bytes()).unwrap();
    }
    for (s, _) in &t6 {
        w.write_all(&s.to_le_bytes()).unwrap();
    }
    for (_, c) in &t6 {
        w.write_all(&c.to_le_bytes()).unwrap();
    }
    w.flush().unwrap();
    let bytes = 20 + t4.len() * 6 + t6.len() * 10;
    if turkish() {
        println!("IPv4: {} satır -> {} aralık | IPv6: {} satır -> {} aralık | hatalı: {} | {} bayt | etiket: {}", n4_in, t4.len(), n6_in, t6.len(), bad, bytes, label);
    } else {
        println!("IPv4: {} rows -> {} ranges | IPv6: {} rows -> {} ranges | bad: {} | {} bytes | label: {}", n4_in, t4.len(), n6_in, t6.len(), bad, bytes, label);
    }
}
