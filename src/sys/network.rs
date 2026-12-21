//! Aynı aktarımı hem fiziksel bağdaştırıcıda hem de sanal köprüde sayma.
use super::Traffic;
use std::collections::HashMap;
use std::time::Instant;

#[cfg(windows)]
type Id = u64;
#[cfg(not(windows))]
type Id = String;
type Counters = HashMap<Id, (u64, u64)>;

#[derive(Default)]
pub struct Monitor {
    #[cfg(not(windows))]
    networks: sysinfo::Networks,
    previous: Option<(Instant, Counters)>,
}

impl Monitor {
    pub fn sample(&mut self) -> Option<Traffic> {
        #[cfg(windows)]
        let current = physical_counters()?;
        #[cfg(not(windows))]
        let current = {
            self.networks.refresh(true);
            self.networks.iter()
                .filter(|(name, _)| physical(name))
                .map(|(name, data)| (name.clone(), (data.total_received(), data.total_transmitted())))
                .collect()
        };
        let now = Instant::now();
        let traffic = self.previous.as_ref().and_then(|(last, previous)| {
            rates(previous, &current, now.duration_since(*last).as_secs_f32())
        });
        self.previous = Some((now, current));
        traffic
    }
}

// Yeni bağlanan ya da sayacı sıfırlanan kart anlık bir sıçrama yaratmasın.
fn rates(previous: &Counters, current: &Counters, seconds: f32) -> Option<Traffic> {
    if seconds <= 0.0 || current.is_empty() {
        return None;
    }
    let mut result = Traffic::default();
    for (id, &(rx, tx)) in current {
        if let Some(&(old_rx, old_tx)) = previous.get(id) {
            result.down += rx.saturating_sub(old_rx) as f32 / seconds;
            result.up += tx.saturating_sub(old_tx) as f32 / seconds;
        }
    }
    Some(result)
}

#[cfg(windows)]
fn physical_counters() -> Option<Counters> {
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
    let mut table = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts(std::ptr::addr_of!((*table).Table).cast(), (*table).NumEntries as usize);
        let result = hardware_rows(rows);
        FreeMibTable(table.cast());
        Some(result)
    }
}

#[cfg(windows)]
fn hardware_rows(rows: &[windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2]) -> Counters {
    // MIB_IF_ROW2.InterfaceAndOperStatusFlags.HardwareInterface ilk bittir.
    rows.iter()
        .filter(|row| row.InterfaceAndOperStatusFlags._bitfield & 1 != 0)
        .map(|row| (unsafe { row.InterfaceLuid.Value }, (row.InOctets, row.OutOctets)))
        .collect()
}

#[cfg(target_os = "linux")]
fn physical(name: &str) -> bool {
    std::path::Path::new("/sys/class/net").join(name).join("device").is_symlink()
}

// Wi-Fi ve Ethernet için BSD adlarını kullan. Skywalk sürücülerinde
// IONetworkInterface sınıfına bağımlı kalma.
#[cfg(any(target_os = "macos", test))]
fn macos_interface(name: &str) -> bool {
    name.strip_prefix("en").is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(target_os = "macos")]
use self::macos_interface as physical;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn physical(name: &str) -> bool {
    !matches!(name, "lo" | "lo0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_counts_numbered_en_interfaces_only() {
        for name in ["en0", "en1", "en12"] {
            assert!(macos_interface(name), "{name}");
        }
        for name in ["lo0", "utun3", "bridge0", "awdl0", "llw0", "anpi0", "en", "en0.1", "enx1"] {
            assert!(!macos_interface(name), "{name}");
        }
    }

    #[test]
    fn ignores_new_reset_and_removed_counters() {
        let id = |n: u32| n.to_string().parse::<Id>().unwrap();
        let old = Counters::from([(id(1), (500, 300)), (id(2), (200, 300)), (id(3), (900, 900))]);
        let new = Counters::from([(id(1), (900, 500)), (id(2), (10, 500)), (id(4), (900, 900))]);
        let traffic = rates(&old, &new, 2.0).unwrap();
        assert_eq!((traffic.down, traffic.up), (200.0, 200.0));
        assert!(rates(&old, &new, 0.0).is_none());
        assert!(rates(&old, &Counters::new(), 1.0).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn wsl_mirror_does_not_count_as_upload() {
        use windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2;
        let mut ethernet = MIB_IF_ROW2::default();
        ethernet.InterfaceLuid.Value = 1;
        ethernet.InterfaceAndOperStatusFlags._bitfield = 0b11;
        let mut wsl = MIB_IF_ROW2::default();
        wsl.InterfaceLuid.Value = 2;
        wsl.InterfaceAndOperStatusFlags._bitfield = 0b10;
        let old = hardware_rows(&[ethernet, wsl]);
        ethernet.InOctets = 4_200_000;
        ethernet.OutOctets = 50_000;
        wsl.OutOctets = ethernet.InOctets;
        wsl.InOctets = ethernet.OutOctets;
        let traffic = rates(&old, &hardware_rows(&[ethernet, wsl]), 1.0).unwrap();
        assert_eq!((traffic.down, traffic.up), (4_200_000.0, 50_000.0));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loopback_has_no_hardware_device() {
        assert!(!physical("lo"));
    }
}
