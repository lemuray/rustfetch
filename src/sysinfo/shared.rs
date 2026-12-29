#[cfg(feature = "display-info")]
use display_info::DisplayInfo;
use shellver::Shell;
use sysinfo::*;

use crate::{common::*, config::Config};

const BYTES_TO_GB: u64 = 1_000_000_000;
const KIB_TO_MB: u64 = 1024;
const SECONDS_TO_HOURS: u64 = 3600;
const MINUTES_TO_HOURS: u64 = 60;

/// Creates a System variable once and refreshes features according to what is on in the config file
pub fn create_system(config: &Config) -> System {
    let mut sys = System::new();
    if config.display.ram || config.display.swap {
        sys.refresh_memory();
    }
    if config.display.cpu {
        // Refreshing all cpu info is cheap performance-wise and just freshing the cpu name is not
        // really readable with this crate imo
        sys.refresh_cpu_all();
    }
    sys
}

/// Gets RAM usage values and returns them as a formatted String alongside the usage percentage as
/// unsigned int. Returns 0 on all values in case any error occurs
pub fn get_ram_usage(sys: &System) -> Option<(String, String, u64)> {
    let total_kib = (sys.total_memory() / KIB_TO_MB) as f64;
    let used_kib = (sys.used_memory() / KIB_TO_MB) as f64;
    let percentage = get_percentage_from_part(used_kib, total_kib).unwrap_or(0);

    let total = convert_to_bytes(total_kib).ok()?;
    let used = convert_to_bytes(used_kib).ok()?;

    Some((total, used, percentage))
}

/// Gets swap usage values and returns them as a formatted String alongside the usage percentage as
/// unsigned int. Returns 0 on all values in case any error occurs
pub fn get_swap_usage(sys: &System) -> Option<(String, String, u64)> {
    let total_kib = (sys.total_swap() / KIB_TO_MB) as f64;
    let used_kib = (sys.used_swap() / KIB_TO_MB) as f64;
    let percentage = get_percentage_from_part(used_kib, total_kib).unwrap_or(0);

    let total = convert_to_bytes(total_kib).ok()?;
    let used = convert_to_bytes(used_kib).ok()?;

    Some((total, used, percentage))
}

/// Gets system uptime in HHh MMm SSs format
pub fn get_uptime() -> String {
    let uptime_seconds = System::uptime();

    let hours = uptime_seconds / SECONDS_TO_HOURS;
    let minutes = (uptime_seconds % SECONDS_TO_HOURS) / MINUTES_TO_HOURS;
    let seconds = uptime_seconds % MINUTES_TO_HOURS;

    if hours < 1 {
        format!("{:02}m {:02}s", minutes, seconds)
    } else {
        format!("{:02}h {:02}m {:02}s", hours, minutes, seconds)
    }
}

/// Gets disk (root) usage and returns in GB and percentage (floored)
pub fn get_directory_usage(directory: &str) -> Option<(u64, u64, u64)> {
    let disks = Disks::new_with_refreshed_list();

    let disk = match disks
        .iter()
        .find(|disk| disk.mount_point().to_string_lossy() == directory)
        .or_else(|| disks.iter().find(|disk| disk.mount_point() == std::path::Path::new("/")))
    {
        Some(disk) => disk,
        _ => {
            tracing::warn!("Unable to usage for directory {:?}", directory);
            return None;
        },
    };

    let total = disk.total_space();
    let free = disk.available_space();
    let used = total.saturating_sub(free);

    let percentage = get_percentage_from_part(used as f64, total as f64).unwrap_or(0);

    Some((total / BYTES_TO_GB, used / BYTES_TO_GB, percentage))
}

/// Gets os name on any given system
pub fn get_os_name() -> Option<String> {
    System::name().or_else(|| {
        tracing::warn!("Unable to fetch OS name");
        None
    })
}

/// Gets kernel version on any given system
pub fn get_kernel_version() -> Option<String> {
    System::kernel_version().or_else(|| {
        tracing::warn!("Unable to fetch kernel version");
        None
    })
}

/// Gets cpu name on any given system, filters out any comments such as x-core processor
pub fn get_cpu_name(sys: &System) -> Option<String> {
    sys.cpus()
        .first()
        .map(|cpu| {
            let full_name = cpu.brand();
            strip_cpu_name(full_name)
        })
        .or_else(|| {
            tracing::warn!("Unable to fetch CPU name");
            None
        })
}

/// Gets CPU frequency in MHz
pub fn get_cpu_frequency(sys: &System) -> Option<u64> {
    sys.cpus().first().map(|cpu| cpu.frequency()).or_else(|| {
        tracing::warn!("Unable to fetch CPU frequency");
        None
    })
}

/// Gets the pretty version of the GPU through wgpu, this function is really slow (~45ms), so its
/// value is stored in the cache and only retrieved at first startup or if the system ids do not
/// match the ones in the cache
pub fn get_gpu_name_pretty() -> Option<String> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());

    let adapters: Vec<wgpu::Adapter> =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));

    if let Some(adapter) = adapters.into_iter().next() {
        let gpu_name = adapter.get_info().name;
        Some(strip_gpu_name(&gpu_name))
    } else {
        tracing::warn!("No GPU adapter found for WGPU");
        None
    }
}

/// Gets the screen resolution and returns it as (width, height)
#[cfg(feature = "display-info")]
pub fn get_screen_resolution() -> Option<(u64, u64)> {
    let displays = DisplayInfo::all()
        .inspect_err(|e| tracing::warn!("Error fetching displays: {:?}", e))
        .ok()?;
    let display = displays.first()?;
    Some((display.width as u64, display.height as u64))
}

#[cfg(feature = "display-info")]
pub fn get_screen_refresh_rate() -> Option<u64> {
    // repeated variable between this and get_screen_resolution, we can pass a reference if display
    // is true later on
    let displays = DisplayInfo::all()
        .inspect_err(|e| tracing::warn!("Error fetching displays: {:?}", e))
        .ok()?;
    let display = displays.first()?;

    (display.frequency > 0.0).then_some(display.frequency as u64)
}

#[cfg(not(feature = "display-info"))]
pub fn get_screen_resolution() -> Option<(u64, u64)> {
    None
}

#[cfg(not(feature = "display-info"))]
pub fn get_screen_refresh_rate() -> Option<u64> {
    None
}

pub fn get_host_name() -> Option<String> {
    if let Some(host) = System::host_name() {
        Some(host)
    } else {
        tracing::warn!("Unable to get system host name");
        None
    }
}

pub fn get_username() -> String {
    std::env::var("USER").unwrap_or_else(|_| {
        tracing::warn!("Unable to get system username");
        "unknown".to_string()
    })
}

pub fn get_de() -> Option<String> {
    if let Ok(de) = std::env::var("XDG_CURRENT_DESKTOP") {
        Some(de)
    } else {
        tracing::warn!("Unable to get desktop environment name");
        None
    }
}

pub fn get_display_system() -> Option<String> {
    match std::env::var("XDG_SESSION_TYPE").ok().as_deref() {
        Some("wayland") => Some(String::from("Wayland")),
        Some("x11") => Some(String::from("x11")),
        _ => {
            tracing::warn!("Unknown display system, skipping");
            None
        },
    }
}

pub fn get_shell() -> Result<(String, String), std::io::Error> {
    let shell =
        Shell::detect().inspect_err(|e| tracing::warn!("Error detecting shell: {:?}", e))?;
    let name = shell.name().to_string();
    let version = shell.version().unwrap_or_else(|| {
        tracing::warn!("Unable to fetch shell version");
        "unknown".to_string()
    });
    Ok((name, version))
}
