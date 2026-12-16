//! Tek kartı DXGI kimliğiyle izler. PDH sorgusu yalnızca örnekleme iş parçacığında yaşar.
use super::{GpuProgram, GpuStats, ProcEntry};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows::core::PCWSTR;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows_sys::Win32::System::Performance::*;

pub struct Monitor {
    query: isize,
    engine: isize,
    memory: isize,
    luid: String,
    name: String,
    total_mb: f32,
    buffer: Vec<u64>,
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
        let card = (0..)
            .map_while(|i| unsafe { factory.EnumAdapters1(i).ok() })
            .filter_map(|adapter| unsafe { adapter.GetDesc1().ok() })
            .filter(|a| a.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .max_by_key(|a| a.DedicatedVideoMemory)?;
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
            memory: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            name: String::from_utf16_lossy(&card.Description).trim_end_matches('\0').to_owned(),
            luid: format!("luid_0x{:08x}_0x{:08x}_", id.HighPart, id.LowPart),
            total_mb: card.DedicatedVideoMemory as f32 / 1048576.0,
            buffer: Vec::new(),
        })
    }

    pub fn sample(&mut self) -> Option<Sample> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let mut stats = GpuStats { name: self.name.clone(), total_mb: self.total_mb, ..Default::default() };
        let mut by_pid = HashMap::<u32, Vec<(u32, f32)>>::new();
        let mut totals = HashMap::new();
        counters(self.memory, &mut self.buffer, |name, bytes| {
            if on_adapter(name, &self.luid).is_some() {
                stats.used_mb = Some(bytes / 1048576.0);
            }
        });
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
