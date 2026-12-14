//! Hardware probe: what this machine is, measured now.
//!
//! NVIDIA figures come from NVML (the same library `nvidia-smi` uses), CPU, RAM and disks from
//! `sysinfo`. Details the portable crates cannot see (memory module speed, non-NVIDIA adapters,
//! physical disk bus) are read from the OS and are best-effort: when a source is missing the
//! field is empty and a line is added to `warnings`, never a guess.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use nvml_wrapper::enums::device::UsedGpuMemory;
use serde::{Deserialize, Serialize};
use sysinfo::{Disks, ProcessRefreshKind, ProcessesToUpdate, System};

pub const MIB: u64 = 1024 * 1024;
pub const GIB: u64 = 1024 * MIB;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeReport {
    /// Seconds since the Unix epoch when the probe ran.
    pub collected_at: u64,
    pub os: OsInfo,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpus: Vec<GpuInfo>,
    pub gpu_processes: Vec<GpuProcess>,
    pub disks: Vec<DiskInfo>,
    pub physical_disks: Vec<PhysicalDisk>,
    /// Things the probe could not read, in plain words.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsInfo {
    pub name: String,
    pub version: String,
    pub kernel: String,
    pub arch: String,
    /// `windows-console`, `windows-remote`, `wayland`, `x11`, `tty` or `unknown`.
    pub session: String,
    pub graphical: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuInfo {
    pub model: String,
    pub vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub frequency_mhz: u64,
    pub avx2: bool,
    pub avx512: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub modules: Vec<MemoryModule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryModule {
    pub capacity_bytes: u64,
    /// Speed the module is running at now, in MT/s.
    pub configured_speed: Option<u32>,
    /// Speed the firmware reports for the module (often the same as configured).
    pub reported_speed: Option<u32>,
    pub part_number: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub index: u32,
    pub name: String,
    pub vendor: String,
    /// `nvml` for measured NVIDIA cards, `os` for adapters only listed by the OS.
    pub source: String,
    pub vram_total_bytes: Option<u64>,
    pub vram_free_bytes: Option<u64>,
    pub vram_used_bytes: Option<u64>,
    pub driver_version: Option<String>,
    /// CUDA version the driver supports, for example `13.5`.
    pub cuda_version: Option<String>,
    /// CUDA compute capability, for example `12.0`.
    pub compute_capability: Option<String>,
    pub utilization_percent: Option<u32>,
    pub temperature_c: Option<u32>,
    pub power_watts: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuProcess {
    pub gpu_index: u32,
    pub pid: u32,
    pub name: String,
    /// `compute`, `graphics` or `compute+graphics`.
    pub kind: String,
    /// Not available under the Windows display driver model (WDDM).
    pub used_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskInfo {
    pub mount: String,
    pub name: String,
    pub file_system: String,
    /// `SSD`, `HDD` or `unknown`.
    pub kind: String,
    pub removable: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// True for the disk that holds the models directory.
    pub holds_models: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalDisk {
    pub name: String,
    pub media: String,
    pub bus: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeOptions {
    /// Where model files live or will live; used to mark the disk that matters.
    pub models_dir: Option<PathBuf>,
}

/// Runs the full probe. Never fails: missing sources become warnings.
pub fn probe(options: &ProbeOptions) -> ProbeReport {
    let mut warnings = Vec::new();
    let mut sys = System::new_all();
    sys.refresh_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());

    let extras = os_extras(&mut warnings);
    let (mut gpus, gpu_processes) = nvidia(&sys, &mut warnings);
    // Adapters the OS lists that NVML did not cover (integrated graphics, other vendors).
    for adapter in &extras.adapters {
        let covered = gpus.iter().any(|g| g.name.eq_ignore_ascii_case(&adapter.name));
        if !covered {
            gpus.push(GpuInfo {
                index: gpus.len() as u32,
                name: adapter.name.clone(),
                vendor: vendor_of(&adapter.name),
                source: "os".into(),
                vram_total_bytes: None,
                vram_free_bytes: None,
                vram_used_bytes: None,
                driver_version: adapter.driver.clone(),
                cuda_version: None,
                compute_capability: None,
                utilization_percent: None,
                temperature_c: None,
                power_watts: None,
            });
        }
    }

    ProbeReport {
        collected_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        os: os_info(),
        cpu: cpu_info(&sys),
        memory: MemoryInfo {
            total_bytes: sys.total_memory(),
            available_bytes: sys.available_memory(),
            used_bytes: sys.used_memory(),
            modules: extras.modules,
        },
        gpus,
        gpu_processes,
        disks: disks(options.models_dir.as_deref()),
        physical_disks: extras.physical_disks,
        warnings,
    }
}

/// Live NVIDIA figures only (cheap; used for the Machine screen and fit checks).
pub fn gpu_snapshot() -> (Vec<GpuInfo>, Vec<GpuProcess>) {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut warnings = Vec::new();
    nvidia(&sys, &mut warnings)
}

fn os_info() -> OsInfo {
    let (session, graphical) = session();
    OsInfo {
        name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        version: System::long_os_version().or_else(System::os_version).unwrap_or_default(),
        kernel: System::kernel_version().unwrap_or_default(),
        arch: System::cpu_arch(),
        session,
        graphical,
    }
}

#[cfg(windows)]
fn session() -> (String, bool) {
    // SESSIONNAME is `Console` at the physical screen and `RDP-Tcp#N` over Remote Desktop.
    match std::env::var("SESSIONNAME") {
        Ok(name) if name.eq_ignore_ascii_case("console") => ("windows-console".into(), true),
        Ok(_) => ("windows-remote".into(), true),
        Err(_) => ("unknown".into(), false),
    }
}

#[cfg(not(windows))]
fn session() -> (String, bool) {
    let kind = std::env::var("XDG_SESSION_TYPE").unwrap_or_default().to_lowercase();
    if kind == "wayland" || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        ("wayland".into(), true)
    } else if kind == "x11" || std::env::var_os("DISPLAY").is_some() {
        ("x11".into(), true)
    } else if kind == "tty" {
        ("tty".into(), false)
    } else {
        ("unknown".into(), false)
    }
}

fn cpu_info(sys: &System) -> CpuInfo {
    let first = sys.cpus().first();
    CpuInfo {
        model: first.map(|c| c.brand().trim().to_string()).unwrap_or_default(),
        vendor: first.map(|c| c.vendor_id().to_string()).unwrap_or_default(),
        physical_cores: System::physical_core_count(),
        logical_cores: sys.cpus().len(),
        frequency_mhz: first.map(|c| c.frequency()).unwrap_or(0),
        avx2: has_avx2(),
        avx512: has_avx512(),
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn has_avx2() -> bool {
    std::arch::is_x86_feature_detected!("avx2")
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn has_avx512() -> bool {
    std::arch::is_x86_feature_detected!("avx512f")
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn has_avx2() -> bool {
    false
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn has_avx512() -> bool {
    false
}

fn vendor_of(name: &str) -> String {
    let lower = name.to_lowercase();
    if lower.contains("nvidia") || lower.contains("geforce") || lower.contains("rtx") {
        "NVIDIA".into()
    } else if lower.contains("amd") || lower.contains("radeon") {
        "AMD".into()
    } else if lower.contains("intel") {
        "Intel".into()
    } else {
        "unknown".into()
    }
}

fn nvidia(sys: &System, warnings: &mut Vec<String>) -> (Vec<GpuInfo>, Vec<GpuProcess>) {
    let nvml = match Nvml::init() {
        Ok(nvml) => nvml,
        Err(e) => {
            warnings.push(format!("NVML is not available ({e}); NVIDIA GPUs are not measured."));
            return (Vec::new(), Vec::new());
        }
    };
    let driver = nvml.sys_driver_version().ok();
    let cuda = nvml.sys_cuda_driver_version().ok().map(|v| {
        format!(
            "{}.{}",
            nvml_wrapper::cuda_driver_version_major(v),
            nvml_wrapper::cuda_driver_version_minor(v)
        )
    });
    let count = nvml.device_count().unwrap_or(0);
    let mut gpus = Vec::new();
    let mut processes: Vec<GpuProcess> = Vec::new();
    for index in 0..count {
        let device = match nvml.device_by_index(index) {
            Ok(device) => device,
            Err(e) => {
                warnings.push(format!("GPU {index}: could not open ({e})."));
                continue;
            }
        };
        let memory = device.memory_info().ok();
        gpus.push(GpuInfo {
            index,
            name: device.name().unwrap_or_else(|_| format!("NVIDIA GPU {index}")),
            vendor: "NVIDIA".into(),
            source: "nvml".into(),
            vram_total_bytes: memory.as_ref().map(|m| m.total),
            vram_free_bytes: memory.as_ref().map(|m| m.free),
            vram_used_bytes: memory.as_ref().map(|m| m.used),
            driver_version: driver.clone(),
            cuda_version: cuda.clone(),
            compute_capability: device
                .cuda_compute_capability()
                .ok()
                .map(|c| format!("{}.{}", c.major, c.minor)),
            utilization_percent: device.utilization_rates().ok().map(|u| u.gpu),
            temperature_c: device.temperature(TemperatureSensor::Gpu).ok(),
            power_watts: device.power_usage().ok().map(|mw| mw as f32 / 1000.0),
        });

        let mut add = |pid: u32, used: UsedGpuMemory, kind: &str| {
            let used_bytes = match used {
                UsedGpuMemory::Used(bytes) => Some(bytes),
                UsedGpuMemory::Unavailable => None,
            };
            if let Some(existing) = processes.iter_mut().find(|p| p.gpu_index == index && p.pid == pid) {
                if existing.kind != kind {
                    existing.kind = "compute+graphics".into();
                }
                if existing.used_bytes.is_none() {
                    existing.used_bytes = used_bytes;
                }
                return;
            }
            let name = sys
                .process(sysinfo::Pid::from_u32(pid))
                .map(|p| p.name().to_string_lossy().into_owned())
                .unwrap_or_else(|| "(exited or not visible)".into());
            processes.push(GpuProcess { gpu_index: index, pid, name, kind: kind.into(), used_bytes });
        };
        for p in device.running_compute_processes().unwrap_or_default() {
            add(p.pid, p.used_gpu_memory, "compute");
        }
        for p in device.running_graphics_processes().unwrap_or_default() {
            add(p.pid, p.used_gpu_memory, "graphics");
        }
    }
    processes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.pid.cmp(&b.pid)));
    (gpus, processes)
}

fn disks(models_dir: Option<&Path>) -> Vec<DiskInfo> {
    let list = Disks::new_with_refreshed_list();
    // The models disk is the one whose mount point is the longest prefix of the models path.
    let models_mount: Option<PathBuf> = models_dir.and_then(|dir| {
        let dir = nearest_existing(dir);
        list.list()
            .iter()
            .map(|d| d.mount_point().to_path_buf())
            .filter(|mount| path_starts_with(&dir, mount))
            .max_by_key(|mount| mount.as_os_str().len())
    });
    list.list()
        .iter()
        .map(|d| DiskInfo {
            mount: d.mount_point().display().to_string(),
            name: d.name().to_string_lossy().into_owned(),
            file_system: d.file_system().to_string_lossy().into_owned(),
            kind: match d.kind() {
                sysinfo::DiskKind::SSD => "SSD".into(),
                sysinfo::DiskKind::HDD => "HDD".into(),
                sysinfo::DiskKind::Unknown(_) => "unknown".into(),
            },
            removable: d.is_removable(),
            total_bytes: d.total_space(),
            free_bytes: d.available_space(),
            holds_models: models_mount.as_deref() == Some(d.mount_point()),
        })
        .collect()
}

/// Walks up until a path that exists, so a models folder that is not created yet still maps to a disk.
fn nearest_existing(path: &Path) -> PathBuf {
    let mut current = path.to_path_buf();
    loop {
        if let Ok(real) = std::fs::canonicalize(&current) {
            return strip_verbatim(&real);
        }
        if !current.pop() {
            return path.to_path_buf();
        }
    }
}

/// `\\?\C:\x` (what Windows canonicalization returns) to `C:\x`.
pub(crate) fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

fn path_starts_with(path: &Path, prefix: &Path) -> bool {
    if cfg!(windows) {
        let path = path.to_string_lossy().to_lowercase();
        let prefix = prefix.to_string_lossy().to_lowercase();
        path.starts_with(&prefix)
    } else {
        path.starts_with(prefix)
    }
}

#[derive(Debug, Default)]
struct OsExtras {
    modules: Vec<MemoryModule>,
    adapters: Vec<Adapter>,
    physical_disks: Vec<PhysicalDisk>,
}

#[derive(Debug)]
struct Adapter {
    name: String,
    driver: Option<String>,
}

/// Windows: one CIM query for memory modules, display adapters and physical disks.
#[cfg(windows)]
fn os_extras(warnings: &mut Vec<String>) -> OsExtras {
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$out = [ordered]@{
  modules  = @(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { [ordered]@{ capacity = [uint64]$_.Capacity; configured = $_.ConfiguredClockSpeed; speed = $_.Speed; part = "$($_.PartNumber)".Trim() } })
  adapters = @(Get-CimInstance Win32_VideoController | ForEach-Object { [ordered]@{ name = "$($_.Name)"; driver = "$($_.DriverVersion)" } })
  disks    = @(Get-PhysicalDisk | ForEach-Object { [ordered]@{ name = "$($_.FriendlyName)"; media = "$($_.MediaType)"; bus = "$($_.BusType)"; size = [uint64]$_.Size } })
}
$out | ConvertTo-Json -Depth 4 -Compress
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
        .stdin(std::process::Stdio::null())
        .output();
    let output = match output {
        Ok(output) if output.status.success() => output,
        Ok(output) => {
            warnings.push(format!(
                "Windows hardware query failed (exit {:?}); memory speed and extra adapters are unknown.",
                output.status.code()
            ));
            return OsExtras::default();
        }
        Err(e) => {
            warnings.push(format!(
                "Could not run PowerShell ({e}); memory speed and extra adapters are unknown."
            ));
            return OsExtras::default();
        }
    };
    match parse_windows_extras(&String::from_utf8_lossy(&output.stdout)) {
        Some(extras) => extras,
        None => {
            warnings.push("Windows hardware query returned unreadable output.".into());
            OsExtras::default()
        }
    }
}

#[cfg(any(windows, test))]
fn parse_windows_extras(json: &str) -> Option<OsExtras> {
    let value: serde_json::Value = serde_json::from_str(json.trim().trim_start_matches('\u{feff}')).ok()?;
    let array = |key: &str| value.get(key).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let text = |v: &serde_json::Value, key: &str| {
        v.get(key).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string()
    };
    let speed = |v: &serde_json::Value, key: &str| {
        v.get(key).and_then(|x| x.as_u64()).filter(|n| *n > 0).map(|n| n as u32)
    };
    Some(OsExtras {
        modules: array("modules")
            .iter()
            .map(|m| MemoryModule {
                capacity_bytes: m.get("capacity").and_then(|x| x.as_u64()).unwrap_or(0),
                configured_speed: speed(m, "configured"),
                reported_speed: speed(m, "speed"),
                part_number: text(m, "part"),
            })
            .collect(),
        adapters: array("adapters")
            .iter()
            .map(|a| Adapter {
                name: text(a, "name"),
                driver: Some(text(a, "driver")).filter(|d| !d.is_empty()),
            })
            .filter(|a| !a.name.is_empty())
            .collect(),
        physical_disks: array("disks")
            .iter()
            .map(|d| PhysicalDisk {
                name: text(d, "name"),
                media: text(d, "media"),
                bus: text(d, "bus"),
                size_bytes: d.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
            })
            .collect(),
    })
}

/// Other systems: module speed needs root (`dmidecode`), so it is left empty and said so.
#[cfg(not(windows))]
fn os_extras(warnings: &mut Vec<String>) -> OsExtras {
    warnings.push("Memory module speed is not readable without root on this OS.".into());
    OsExtras::default()
}

impl ProbeReport {
    /// The NVIDIA card with the most VRAM: the one models are budgeted against.
    pub fn primary_gpu(&self) -> Option<&GpuInfo> {
        self.gpus.iter().filter(|g| g.source == "nvml").max_by_key(|g| g.vram_total_bytes.unwrap_or(0))
    }

    /// Human-readable summary for `saraswati probe`.
    pub fn render_text(&self) -> String {
        use std::fmt::Write as _;
        let gib = |bytes: u64| bytes as f64 / GIB as f64;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "OS       {} ({}), kernel {}, {}",
            self.os.version, self.os.arch, self.os.kernel, self.os.session
        );
        let cores = self.cpu.physical_cores.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
        let _ = writeln!(
            out,
            "CPU      {} ({} cores / {} threads), AVX2 {}, AVX-512 {}",
            self.cpu.model,
            cores,
            self.cpu.logical_cores,
            yes_no(self.cpu.avx2),
            yes_no(self.cpu.avx512)
        );
        let _ = writeln!(
            out,
            "RAM      {:.1} GiB total, {:.1} GiB available",
            gib(self.memory.total_bytes),
            gib(self.memory.available_bytes)
        );
        for m in &self.memory.modules {
            let speed = match (m.configured_speed, m.reported_speed) {
                (Some(c), _) => format!("running at {c} MT/s"),
                (None, Some(s)) => format!("{s} MT/s"),
                (None, None) => "speed unknown".into(),
            };
            let _ =
                writeln!(out, "  module {:.0} GiB, {speed}, part {}", gib(m.capacity_bytes), m.part_number);
        }
        for g in &self.gpus {
            match (g.vram_total_bytes, g.vram_free_bytes) {
                (Some(total), Some(free)) => {
                    let _ = writeln!(
                        out,
                        "GPU {}    {}: {:.1} GiB VRAM, {:.1} GiB free now ({} MiB of {} MiB), driver {}, CUDA {}, compute capability {}",
                        g.index,
                        g.name,
                        gib(total),
                        gib(free),
                        free / MIB,
                        total / MIB,
                        g.driver_version.as_deref().unwrap_or("?"),
                        g.cuda_version.as_deref().unwrap_or("?"),
                        g.compute_capability.as_deref().unwrap_or("?"),
                    );
                }
                _ => {
                    let _ = writeln!(
                        out,
                        "GPU {}    {} ({}; not usable for CUDA, driver {})",
                        g.index,
                        g.name,
                        g.vendor,
                        g.driver_version.as_deref().unwrap_or("?")
                    );
                }
            }
        }
        if !self.gpu_processes.is_empty() {
            let _ = writeln!(out, "GPU users now ({}):", self.gpu_processes.len());
            for p in &self.gpu_processes {
                let used = p.used_bytes.map(|b| format!("{} MiB", b / MIB)).unwrap_or_else(|| "n/a".into());
                let _ = writeln!(out, "  {:<34} pid {:<6} {:<16} {used}", p.name, p.pid, p.kind);
            }
        }
        for d in &self.disks {
            let _ = writeln!(
                out,
                "Disk     {} {} {}: {:.0} GiB free of {:.0} GiB ({:.0}% free){}",
                d.mount,
                d.kind,
                d.file_system,
                gib(d.free_bytes),
                gib(d.total_bytes),
                if d.total_bytes > 0 { d.free_bytes as f64 * 100.0 / d.total_bytes as f64 } else { 0.0 },
                if d.holds_models { "  <- models" } else { "" }
            );
        }
        for d in &self.physical_disks {
            let _ =
                writeln!(out, "  drive  {} ({} {}, {:.0} GiB)", d.name, d.bus, d.media, gib(d.size_bytes));
        }
        for w in &self.warnings {
            let _ = writeln!(out, "note     {w}");
        }
        out
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_extras() {
        let json = r#"{"modules":[{"capacity":17179869184,"configured":4800,"speed":4800,"part":"F5-6000J3636F16G"}],
            "adapters":[{"name":"NVIDIA GeForce RTX 5060 Ti","driver":"32.0.16.2101"},{"name":"AMD Radeon(TM) Graphics","driver":""}],
            "disks":[{"name":"KLEVV","media":"SSD","bus":"NVMe","size":1000204886016}]}"#;
        let extras = parse_windows_extras(json).expect("parses");
        assert_eq!(extras.modules.len(), 1);
        assert_eq!(extras.modules[0].configured_speed, Some(4800));
        assert_eq!(extras.modules[0].capacity_bytes, 16 * GIB);
        assert_eq!(extras.adapters.len(), 2);
        assert_eq!(extras.adapters[1].driver, None);
        assert_eq!(extras.physical_disks[0].bus, "NVMe");
    }

    #[test]
    fn rejects_garbage_extras() {
        assert!(parse_windows_extras("not json").is_none());
    }

    #[test]
    fn vendor_from_name() {
        assert_eq!(vendor_of("NVIDIA GeForce RTX 5060 Ti"), "NVIDIA");
        assert_eq!(vendor_of("AMD Radeon(TM) Graphics"), "AMD");
        assert_eq!(vendor_of("Mystery Adapter"), "unknown");
    }

    #[test]
    fn verbatim_prefix_is_stripped() {
        assert_eq!(strip_verbatim(Path::new(r"\\?\C:\Users")), PathBuf::from(r"C:\Users"));
        assert_eq!(strip_verbatim(Path::new("/home/x")), PathBuf::from("/home/x"));
    }

    #[test]
    fn probe_reports_this_machine() {
        let report = probe(&ProbeOptions { models_dir: std::env::current_dir().ok() });
        assert!(report.cpu.logical_cores > 0);
        assert!(report.memory.total_bytes > 0);
        assert!(!report.disks.is_empty());
        assert!(report.disks.iter().filter(|d| d.holds_models).count() <= 1);
        // The JSON form round-trips.
        let json = serde_json::to_string(&report).expect("serializes");
        let back: ProbeReport = serde_json::from_str(&json).expect("deserializes");
        assert_eq!(back.cpu.model, report.cpu.model);
    }
}
