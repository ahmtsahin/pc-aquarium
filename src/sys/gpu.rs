//! Tek kartı DXGI kimliğiyle izler. PDH sorgusu yalnızca örnekleme iş parçacığında yaşar.
use super::{GpuProgram, GpuStats, ProcEntry};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows::core::PCWSTR;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device, D3D12_FEATURE_ARCHITECTURE, D3D12_FEATURE_DATA_ARCHITECTURE};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows_sys::Win32::System::Performance::*;

pub struct Monitor {
    query: isize,
    engine: isize,
    dedicated: isize,
    shared: Option<isize>,
    luid: String,
    name: String,
    dedicated_mb: f32,
    shared_mb: f32,
    buffer: Vec<u64>,
}

// wgpu'nun kullandığı kart farklı olabilir. Bellek mimarisini izlenen karttan sor.
fn unified_memory(adapter: &IDXGIAdapter1) -> Option<bool> {
    let mut device: Option<ID3D12Device> = None;
    let mut arch = D3D12_FEATURE_DATA_ARCHITECTURE::default();
    unsafe {
        D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
        device?.CheckFeatureSupport(
            D3D12_FEATURE_ARCHITECTURE,
            std::ptr::addr_of_mut!(arch).cast(),
            std::mem::size_of_val(&arch) as u32,
        ).ok()?;
    }
    Some(arch.UMA.as_bool())
}

fn memory_stats(stats: &mut GpuStats, dedicated: (Option<f32>, f32), shared: Option<(Option<f32>, f32)>) {
    stats.used_mb = dedicated.0;
    stats.total_mb = dedicated.1;
    stats.shared = shared.is_some();
    if let Some((used, total)) = shared {
        stats.total_mb += total;
        // Eksik sayacı sıfır sayıp kullanım oranını olduğundan düşük gösterme.
        stats.used_mb = stats.used_mb.zip(used).map(|(d, s)| d + s);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

impl Monitor {
    pub fn new() -> Option<Self> {
        // Dahili ve harici kart varsa en fazla ayrılmış belleği olanı seç.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
        let (adapter, card) = (0..)
            .map_while(|i| unsafe { factory.EnumAdapters1(i).ok() })
            .filter_map(|a| unsafe { a.GetDesc1().ok().map(|desc| (a, desc)) })
            .filter(|(_, a)| a.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .max_by_key(|(_, a)| a.DedicatedVideoMemory)?;
        let integrated = unified_memory(&adapter).unwrap_or(card.DedicatedVideoMemory == 0);
        let id = card.AdapterLuid;
        let mut query = 0;
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut handle = 0;
            if unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut handle) } == 0 { handle } else { 0 }
        };
        Some(Self {
            query,
            engine: add(r"\GPU Engine(*)\Utilization Percentage"),
            dedicated: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            shared: integrated.then(|| add(r"\GPU Adapter Memory(*)\Shared Usage")),
            name: String::from_utf16_lossy(&card.Description).trim_end_matches('\0').to_owned(),
            luid: format!("luid_0x{:08x}_0x{:08x}_", id.HighPart, id.LowPart),
            dedicated_mb: card.DedicatedVideoMemory as f32 / 1048576.0,
            shared_mb: card.SharedSystemMemory as f32 / 1048576.0,
            buffer: Vec::new(),
        })
    }

    pub fn sample(&mut self) -> Option<Sample> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let mut stats = GpuStats { name: self.name.clone(), ..Default::default() };
        let mut by_pid = HashMap::<u32, Vec<(u32, f32)>>::new();
        let mut totals = HashMap::new();
        let mut memory = |handle| {
            let mut used = None;
            counters(handle, &mut self.buffer, |name, bytes| {
                if on_adapter(name, &self.luid).is_some() {
                    used = Some(bytes / 1048576.0);
                }
            });
            used
        };
        let dedicated = memory(self.dedicated).or_else(|| (self.dedicated_mb == 0.0).then_some(0.0));
        memory_stats(&mut stats, (dedicated, self.dedicated_mb), self.shared.map(|h| (memory(h), self.shared_mb)));
        counters(self.engine, &mut self.buffer, |name, value| {
            let Some((pid, engine)) = engine_id(name, &self.luid) else { return };
            let total = totals.entry(engine).or_insert(0.0);
            if value > 0.0 {
                *total += value;
                by_pid.entry(pid).or_default().push((engine, value));
            }
        });
        stats.load = totals.into_values().reduce(f32::max).map(|v| v.min(100.0));
        (stats.load.is_some() || stats.used_mb.is_some()).then_some(Sample { stats, by_pid })
    }
}

// PDH, LUID içindeki onaltılık basamakları büyük veya küçük harflerle verebilir.
fn on_adapter<'a>(name: &'a str, luid: &str) -> Option<&'a str> {
    name.get(..luid.len())?.eq_ignore_ascii_case(luid).then(|| &name[luid.len()..])
}

fn engine_id(name: &str, luid: &str) -> Option<(u32, u32)> {
    let (pid, rest) = name.strip_prefix("pid_")?.split_once('_')?;
    let (_, engine) = on_adapter(rest, luid)?.split_once("_eng_")?;
    Some((pid.parse().ok()?, engine.split_once('_')?.0.parse().ok()?))
}

// PDH aynı arabelleğe önce öğeleri, ardından UTF-16 adlarını yazar.
fn counters(counter: isize, buffer: &mut Vec<u64>, mut visit: impl FnMut(&str, f32)) {
    if counter == 0 {
        return;
    }
    let mut bytes = 0;
    let mut count = 0;
    unsafe {
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut()) != PDH_MORE_DATA {
            return;
        }
        buffer.resize((bytes as usize).div_ceil(8), 0);
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items) != 0 {
            return;
        }
        for item in std::slice::from_raw_parts(items, count as usize) {
            if item.FmtValue.CStatus <= 1 && !item.szName.is_null() {
                let value = item.FmtValue.Anonymous.doubleValue as f32;
                if value.is_finite() && value >= 0.0 {
                    visit(&PCWSTR(item.szName).to_string().unwrap_or_default(), value);
                }
            }
        }
    }
}

pub struct Sample {
    stats: GpuStats,
    by_pid: HashMap<u32, Vec<(u32, f32)>>,
}

impl Sample {
    // Aynı motoru paylaşan süreçleri topla. Paralel çalışan motorların en yoğunu esas alınır.
    pub fn program(&mut self, entry: &ProcEntry, pids: &[u32]) {
        let mut engines = HashMap::new();
        for pid in pids {
            if let Some(values) = self.by_pid.get(pid) {
                for &(engine, value) in values {
                    *engines.entry(engine).or_insert(0.0) += value;
                }
            }
        }
        let load = engines.into_values().fold(0.0, f32::max).min(100.0);
        if load >= 0.05 {
            self.stats.programs.push(GpuProgram { key: entry.key.clone(), title: entry.title().into(), load });
        }
    }

    pub fn finish(mut self) -> GpuStats {
        self.stats.programs.sort_by(|a, b| b.load.total_cmp(&a.load).then(a.key.cmp(&b.key)));
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrated_memory_includes_shared_usage_and_capacity() {
        let mut stats = GpuStats::default();
        memory_stats(&mut stats, (Some(400.0), 512.0), Some((Some(2048.0), 8192.0)));
        assert!(stats.shared);
        assert_eq!(stats.used_mb, Some(2448.0));
        assert_eq!(stats.total_mb, 8704.0);
        assert_eq!(stats.fill(), Some(2448.0 / 8704.0));
        memory_stats(&mut stats, (Some(400.0), 512.0), Some((None, 8192.0)));
        assert_eq!(stats.fill(), None);
        memory_stats(&mut stats, (Some(400.0), 512.0), None);
        assert!(!stats.shared);
        assert_eq!(stats.fill(), Some(400.0 / 512.0));
    }

    #[test]
    fn isolates_adapter_and_groups_pids_by_engine() {
        let name = "pid_123_luid_0x00000000_0x0000ABCD_phys_0_eng_11_engtype_3D";
        assert_eq!(engine_id(name, "luid_0x00000000_0x0000abcd_"), Some((123, 11)));
        assert_eq!(engine_id(name, "luid_0x00000000_0x00001234_"), None);
        let mut sample = Sample {
            stats: GpuStats::default(),
            by_pid: HashMap::from([(123, vec![(11, 40.0), (3, 55.0)]), (456, vec![(11, 30.0)])]),
        };
        let demo = super::super::demo::Demo::new(1).step(1.0);
        sample.program(&demo.entries[0], &[123, 456]);
        assert_eq!(sample.finish().programs[0].load, 70.0);
    }
}
