use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::time::Instant;
use sysinfo::{Components, Disks, System};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareProfile {
    Light,
    Balanced,
    Advanced,
    Workstation,
}

impl HardwareProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            HardwareProfile::Light => "Light",
            HardwareProfile::Balanced => "Balanced",
            HardwareProfile::Advanced => "Advanced",
            HardwareProfile::Workstation => "Workstation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerMode {
    Silent,
    PowerSaver,
    Balanced,
    MaxPerformance,
}

impl PowerMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            PowerMode::Silent => "Silent",
            PowerMode::PowerSaver => "PowerSaver",
            PowerMode::Balanced => "Balanced",
            PowerMode::MaxPerformance => "MaxPerformance",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub id: String,
    pub os_name: String,
    pub arch: String,
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_threads: usize,
    pub total_ram_mb: u64,
    pub free_ram_mb: u64,
    pub gpu_name: String,
    pub vram_mb: u64,
    pub unified_memory: bool,
    pub backends: Vec<String>,
    pub video_hw_encode: Vec<String>,
    pub storage_free_gb: f64,
    pub temp_celsius: Option<f32>,
    pub on_battery: bool,
    pub power_source: String,
    pub benchmark_score: f64,
    pub profile: HardwareProfile,
    pub thermal_throttle_active: bool,
    pub recommended_concurrency: usize,
    #[serde(default)]
    pub gpu_utilization_pct: Option<f32>,
    #[serde(default)]
    pub vram_used_mb: Option<u64>,
    pub created_at: String,
}

#[cfg(target_os = "windows")]
pub fn quiet_cmd(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new(bin);
    cmd.creation_flags(0x0800_0000);
    cmd
}

#[cfg(not(target_os = "windows"))]
pub fn quiet_cmd(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    Command::new(bin)
}

fn probe_nvidia_gpu() -> Option<(String, u64, Option<u64>, Option<f32>)> {
    let out = quiet_cmd("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.used,utilization.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next()?.trim();
    let mut parts = line.split(',');
    let name = parts.next()?.trim().to_string();
    let vram = parts.next()?.trim().parse::<u64>().unwrap_or(0);
    let vram_used = parts.next().and_then(|s| s.trim().parse::<u64>().ok());
    let util = parts.next().and_then(|s| s.trim().parse::<f32>().ok());
    Some((name, vram, vram_used, util))
}

#[cfg(target_os = "windows")]
fn probe_windows_gpu() -> Option<(String, u64)> {
    let out = quiet_cmd("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object -First 1 Name,AdapterRAM | ConvertTo-Json -Compress",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let name = json.get("Name")?.as_str()?.trim().to_string();
    let ram_bytes = json.get("AdapterRAM").and_then(|v| v.as_u64()).unwrap_or(0);
    Some((name, ram_bytes / (1024 * 1024)))
}

#[cfg(not(target_os = "windows"))]
fn probe_windows_gpu() -> Option<(String, u64)> {
    None
}

fn run_cpu_microbenchmark() -> f64 {
    let start = Instant::now();
    let mut acc: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 1u64..=1_500_000 {
        acc = acc.wrapping_mul(6364136223846793005).wrapping_add(i);
        acc ^= acc >> 21;
    }
    std::hint::black_box(acc);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let clamped = ms.max(0.5);
    (1000.0 / clamped).min(100.0) * 10.0
}

pub fn classify_profile(
    total_ram_mb: u64,
    vram_mb: u64,
    unified_memory: bool,
    logical_threads: usize,
    benchmark_score: f64,
) -> HardwareProfile {
    let effective_gpu = if unified_memory { total_ram_mb / 2 } else { vram_mb };
    if effective_gpu >= 22_000 && total_ram_mb >= 60_000 && logical_threads >= 16 {
        HardwareProfile::Workstation
    } else if effective_gpu >= 11_000 && total_ram_mb >= 28_000 {
        HardwareProfile::Advanced
    } else if effective_gpu >= 5_500 || (total_ram_mb >= 15_000 && benchmark_score >= 40.0) {
        HardwareProfile::Balanced
    } else {
        HardwareProfile::Light
    }
}

pub fn detect_hardware(db: Option<&DbPool>) -> Result<HardwareSnapshot> {
    let mut sys = System::new_all();
    sys.refresh_all();

    let os_name = System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_string());
    let arch = std::env::consts::ARCH.to_string();
    let cpus = sys.cpus();
    let cpu_brand = cpus
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{arch} CPU"));
    let physical_cores = sys.physical_core_count().unwrap_or_else(|| cpus.len().max(1));
    let logical_threads = cpus.len().max(1);

    let total_ram_mb = sys.total_memory() / (1024 * 1024);
    let free_ram_mb = sys.available_memory() / (1024 * 1024);

    let unified_memory = std::env::consts::OS == "macos" && arch == "aarch64";
    let (gpu_name, vram_mb, vram_used_mb, gpu_utilization_pct, mut backends, mut video_hw_encode) =
        if let Some((n, v, used, util)) = probe_nvidia_gpu() {
            (
                n,
                v,
                used,
                util,
                vec!["CUDA".into(), "Vulkan".into(), "CPU".into()],
                vec!["NVENC_H264".into(), "NVENC_HEVC".into()],
            )
        } else if unified_memory {
            (
                "Apple Silicon Unified GPU".into(),
                total_ram_mb / 2,
                None,
                None,
                vec!["Metal".into(), "MLX".into(), "CPU".into()],
                vec!["VideoToolbox".into()],
            )
        } else if let Some((win_name, win_vram)) = probe_windows_gpu() {
            let low = win_name.to_lowercase();
            let (bks, encs) = if low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx") {
                (vec!["CUDA".into(), "DirectML".into(), "Vulkan".into(), "CPU".into()], vec!["NVENC_H264".into(), "Software_x264".into()])
            } else if low.contains("amd") || low.contains("radeon") {
                (vec!["DirectML".into(), "Vulkan".into(), "CPU".into()], vec!["AMF_H264".into(), "Software_x264".into()])
            } else if low.contains("intel") {
                (vec!["DirectML".into(), "Vulkan".into(), "CPU".into()], vec!["QSV_H264".into(), "Software_x264".into()])
            } else {
                (vec!["DirectML".into(), "Vulkan".into(), "CPU".into()], vec!["Software_x264".into()])
            };
            (win_name, win_vram, None, None, bks, encs)
        } else if std::env::consts::OS == "windows" {
            (
                "Integrated / DirectML Adapter".into(),
                0,
                None,
                None,
                vec!["DirectML".into(), "Vulkan".into(), "CPU".into()],
                vec!["Software_x264".into()],
            )
        } else {
            (
                "CPU / OpenCL Fallback".into(),
                0,
                None,
                None,
                vec!["Vulkan".into(), "CPU".into()],
                vec!["Software_x264".into()],
            )
        };

    if backends.is_empty() {
        backends.push("CPU".into());
    }
    if video_hw_encode.is_empty() {
        video_hw_encode.push("Software_x264".into());
    }

    let disks = Disks::new_with_refreshed_list();
    let storage_free_bytes: u64 = disks.iter().map(|d| d.available_space()).max().unwrap_or(0);
    let storage_free_gb = (storage_free_bytes as f64) / (1024.0 * 1024.0 * 1024.0);

    let components = Components::new_with_refreshed_list();
    let temp_celsius = components
        .iter()
        .map(|c| c.temperature())
        .filter(|t| *t > 0.0 && *t < 150.0)
        .fold(None::<f32>, |acc, t| Some(acc.map_or(t, |m| m.max(t))));

    let benchmark_score = run_cpu_microbenchmark();
    let profile = classify_profile(total_ram_mb, vram_mb, unified_memory, logical_threads, benchmark_score);

    // Safe thermal/memory throttling guardrails (never alters hardware voltages/clocks)
    let thermal_throttle_active = temp_celsius.map(|t| t > 88.0).unwrap_or(false) || free_ram_mb < 1024;
    let base_conc = match profile {
        HardwareProfile::Light => 1,
        HardwareProfile::Balanced => 2,
        HardwareProfile::Advanced => 3,
        HardwareProfile::Workstation => 4,
    };
    let recommended_concurrency = if thermal_throttle_active { 1 } else { base_conc };

    let snap = HardwareSnapshot {
        id: Uuid::new_v4().to_string(),
        os_name,
        arch,
        cpu_brand,
        physical_cores,
        logical_threads,
        total_ram_mb,
        free_ram_mb,
        gpu_name,
        vram_mb,
        unified_memory,
        backends,
        video_hw_encode,
        storage_free_gb,
        temp_celsius,
        on_battery: false,
        power_source: "AC / Desktop Default".into(),
        benchmark_score,
        profile,
        thermal_throttle_active,
        recommended_concurrency,
        gpu_utilization_pct,
        vram_used_mb,
        created_at: Utc::now().to_rfc3339(),
    };

    if let Some(pool) = db {
        let conn = pool.lock().unwrap();
        conn.execute(
            "INSERT INTO hardware_snapshots
            (id, os_name, arch, cpu_brand, physical_cores, logical_threads, total_ram_mb, free_ram_mb,
             gpu_name, vram_mb, unified_memory, backends_json, storage_free_gb, temp_celsius, on_battery,
             benchmark_score, profile, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
            params![
                snap.id,
                snap.os_name,
                snap.arch,
                snap.cpu_brand,
                snap.physical_cores as i64,
                snap.logical_threads as i64,
                snap.total_ram_mb as i64,
                snap.free_ram_mb as i64,
                snap.gpu_name,
                snap.vram_mb as i64,
                snap.unified_memory as i32,
                serde_json::to_string(&snap.backends)?,
                snap.storage_free_gb,
                snap.temp_celsius,
                snap.on_battery as i32,
                snap.benchmark_score,
                snap.profile.as_str(),
                snap.created_at
            ],
        )?;
    }
    Ok(snap)
}
