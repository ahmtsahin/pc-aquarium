//! Çevrimdışı IP → ülke araması.
//!
//! Tablo derleme sırasında uygulamanın içine gömülür; hiçbir adres bilgisayardan dışarı
//! gönderilmez. Veri: DB-IP "IP to Country Lite" (https://db-ip.com), CC BY 4.0.

use super::{cc, CC_LAN};
use std::net::{Ipv4Addr, Ipv6Addr};

static TABLE: &[u8] = include_bytes!("../../assets/ipcountry.bin");

pub struct Geo {
    n4: usize,
    n6: usize,
    start4: usize,
    code4: usize,
    start6: usize,
    code6: usize,
    label: String,
}

fn u16_at(o: usize) -> u16 {
    u16::from_le_bytes([TABLE[o], TABLE[o + 1]])
}

fn u32_at(o: usize) -> u32 {
    u32::from_le_bytes([TABLE[o], TABLE[o + 1], TABLE[o + 2], TABLE[o + 3]])
}

fn u64_at(o: usize) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&TABLE[o..o + 8]);
    u64::from_le_bytes(b)
}

impl Geo {
    pub fn load() -> Option<Geo> {
        if TABLE.len() < 20 || &TABLE[0..4] != b"IPC1" {
            return None;
        }
        let n4 = u32_at(4) as usize;
        let n6 = u32_at(8) as usize;
        let label = String::from_utf8_lossy(&TABLE[12..20]).trim_end_matches('\0').to_string();
        let start4 = 20;
        let code4 = start4 + n4 * 4;
        let start6 = code4 + n4 * 2;
        let code6 = start6 + n6 * 8;
        if TABLE.len() < code6 + n6 * 2 {
            return None;
        }
        Some(Geo { n4, n6, start4, code4, start6, code6, label })
    }

    /// Tablonun tarihi (ör. "2026-12").
    pub fn label(&self) -> &str {
        &self.label
    }

    fn lookup4(&self, ip: u32) -> u16 {
        // Adresten küçük-eşit en büyük başlangıcı bul.
        let (mut lo, mut hi) = (0usize, self.n4);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if u32_at(self.start4 + mid * 4) <= ip {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            0
        } else {
            u16_at(self.code4 + (lo - 1) * 2)
        }
    }

    fn lookup6(&self, top: u64) -> u16 {
        let (mut lo, mut hi) = (0usize, self.n6);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if u64_at(self.start6 + mid * 8) <= top {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            0
        } else {
            u16_at(self.code6 + (lo - 1) * 2)
        }
    }

    /// `None`: bağlantı sayılmaz (bu bilgisayarın kendisi, çoklu yayın).
    /// `Some(CC_LAN)`: yerel ağ. `Some(0)`: ülkesi bilinmiyor.
    pub fn v4(&self, ip: Ipv4Addr) -> Option<u16> {
        let o = ip.octets();
        if ip.is_loopback() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
            return None;
        }
        let cgnat = o[0] == 100 && (o[1] & 0xC0) == 64;
        if ip.is_private() || ip.is_link_local() || cgnat {
            return Some(CC_LAN);
        }
        Some(self.lookup4(u32::from(ip)))
    }

    pub fn v6(&self, ip: Ipv6Addr) -> Option<u16> {
        if let Some(v4) = ip.to_ipv4_mapped() {
            return self.v4(v4);
        }
        if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
            return None;
        }
        let seg = ip.segments();
        let link_local = (seg[0] & 0xffc0) == 0xfe80;
        let unique_local = (seg[0] & 0xfe00) == 0xfc00;
        if link_local || unique_local {
            return Some(CC_LAN);
        }
        Some(self.lookup6((u128::from(ip) >> 64) as u64))
    }
}

/// (kod, Türkçe, İngilizce)
const NAMES: &[(&str, &str, &str)] = &[
    ("US", "ABD", "United States"),
    ("TR", "Türkiye", "Türkiye"),
    ("DE", "Almanya", "Germany"),
    ("NL", "Hollanda", "Netherlands"),
    ("GB", "Birleşik Krallık", "United Kingdom"),
    ("FR", "Fransa", "France"),
    ("IE", "İrlanda", "Ireland"),
    ("SG", "Singapur", "Singapore"),
    ("JP", "Japonya", "Japan"),
    ("RU", "Rusya", "Russia"),
    ("CN", "Çin", "China"),
    ("KR", "Güney Kore", "South Korea"),
    ("IN", "Hindistan", "India"),
    ("BR", "Brezilya", "Brazil"),
    ("CA", "Kanada", "Canada"),
    ("AU", "Avustralya", "Australia"),
    ("IT", "İtalya", "Italy"),
    ("ES", "İspanya", "Spain"),
    ("SE", "İsveç", "Sweden"),
    ("CH", "İsviçre", "Switzerland"),
    ("PL", "Polonya", "Poland"),
    ("FI", "Finlandiya", "Finland"),
    ("NO", "Norveç", "Norway"),
    ("DK", "Danimarka", "Denmark"),
    ("BE", "Belçika", "Belgium"),
    ("AT", "Avusturya", "Austria"),
    ("UA", "Ukrayna", "Ukraine"),
    ("CZ", "Çekya", "Czechia"),
    ("RO", "Romanya", "Romania"),
    ("BG", "Bulgaristan", "Bulgaria"),
    ("GR", "Yunanistan", "Greece"),
    ("HU", "Macaristan", "Hungary"),
    ("PT", "Portekiz", "Portugal"),
    ("LU", "Lüksemburg", "Luxembourg"),
    ("IL", "İsrail", "Israel"),
    ("AE", "BAE", "UAE"),
    ("SA", "Suudi Arabistan", "Saudi Arabia"),
    ("EG", "Mısır", "Egypt"),
    ("ZA", "Güney Afrika", "South Africa"),
    ("MX", "Meksika", "Mexico"),
    ("AR", "Arjantin", "Argentina"),
    ("CL", "Şili", "Chile"),
    ("CO", "Kolombiya", "Colombia"),
    ("PE", "Peru", "Peru"),
    ("ID", "Endonezya", "Indonesia"),
    ("MY", "Malezya", "Malaysia"),
    ("TH", "Tayland", "Thailand"),
    ("VN", "Vietnam", "Vietnam"),
    ("PH", "Filipinler", "Philippines"),
    ("HK", "Hong Kong", "Hong Kong"),
    ("TW", "Tayvan", "Taiwan"),
    ("NZ", "Yeni Zelanda", "New Zealand"),
    ("EE", "Estonya", "Estonia"),
    ("LV", "Letonya", "Latvia"),
    ("LT", "Litvanya", "Lithuania"),
    ("IS", "İzlanda", "Iceland"),
    ("AZ", "Azerbaycan", "Azerbaijan"),
    ("GE", "Gürcistan", "Georgia"),
    ("AM", "Ermenistan", "Armenia"),
    ("KZ", "Kazakistan", "Kazakhstan"),
    ("IR", "İran", "Iran"),
    ("IQ", "Irak", "Iraq"),
    ("PK", "Pakistan", "Pakistan"),
    ("BD", "Bangladeş", "Bangladesh"),
    ("NG", "Nijerya", "Nigeria"),
    ("KE", "Kenya", "Kenya"),
    ("MA", "Fas", "Morocco"),
    ("RS", "Sırbistan", "Serbia"),
    ("HR", "Hırvatistan", "Croatia"),
    ("SK", "Slovakya", "Slovakia"),
    ("SI", "Slovenya", "Slovenia"),
    ("CY", "Kıbrıs", "Cyprus"),
    ("BY", "Belarus", "Belarus"),
    ("QA", "Katar", "Qatar"),
    ("LN", "Yerel ağ", "Local network"),
];

/// Ülkenin adı; listede yoksa iki harfli kodu.
pub fn country_name(code: u16, turkish: bool) -> String {
    if code == 0 {
        return if turkish { "Bilinmiyor".to_string() } else { "Unknown".to_string() };
    }
    for (c, tr, en) in NAMES {
        if cc(c) == code {
            return if turkish { tr.to_string() } else { en.to_string() };
        }
    }
    super::cc_str(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_loads_and_resolves_well_known_addresses() {
        let geo = Geo::load().expect("gömülü tablo okunamadı");
        assert!(!geo.label().is_empty());
        // Gömülü tablo, kaynak dosyadaki (DB-IP, 2026-12) karşılıklarıyla aynı sonucu vermeli:
        // Google DNS, Türkiye'nin akademik ağı, RIPE NCC (Amsterdam), Google Frankfurt.
        assert_eq!(geo.v4(Ipv4Addr::new(8, 8, 8, 8)), Some(cc("US")));
        assert_eq!(geo.v4(Ipv4Addr::new(193, 140, 100, 100)), Some(cc("TR")));
        assert_eq!(geo.v6("2001:67c:2e8:22::c100:68b".parse().unwrap()), Some(cc("NL")));
        assert_eq!(geo.v6("2a00:1450:4001:81b::200e".parse().unwrap()), Some(cc("DE")));
        // Her yerden yanıt veren (anycast) adreslere tablo tek bir ülke yazar; Google'ın IPv6
        // DNS'i bu tabloda Kanada görünür. Akvaryumdaki bayrak da tablonun dediğidir.
        assert_eq!(geo.v6("2001:4860:4860::8888".parse().unwrap()), Some(cc("CA")));
    }

    #[test]
    fn local_addresses_never_reach_the_table() {
        let geo = Geo::load().unwrap();
        assert_eq!(geo.v4(Ipv4Addr::new(127, 0, 0, 1)), None);
        assert_eq!(geo.v4(Ipv4Addr::new(192, 168, 1, 20)), Some(CC_LAN));
        assert_eq!(geo.v4(Ipv4Addr::new(10, 3, 2, 1)), Some(CC_LAN));
        assert_eq!(geo.v4(Ipv4Addr::new(100, 72, 0, 9)), Some(CC_LAN));
        assert_eq!(geo.v6("::1".parse().unwrap()), None);
        assert_eq!(geo.v6("fe80::1".parse().unwrap()), Some(CC_LAN));
        assert_eq!(geo.v6("::ffff:192.168.0.5".parse().unwrap()), Some(CC_LAN));
    }

    #[test]
    fn names_fall_back_to_code() {
        assert_eq!(country_name(cc("DE"), true), "Almanya");
        assert_eq!(country_name(cc("DE"), false), "Germany");
        assert_eq!(country_name(cc("XQ"), true), "XQ");
    }
}
