//! Widget catalog and real data providers. CPU, RAM and Clock are the first
//! graphically integrated widgets; all other registrations remain explicitly
//! unavailable until both provider and UI are complete.
use serde::Serialize;
use sysinfo::{Disks, Networks, System};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Clone, Serialize)]
pub enum Value {
    Percent(f64),
    Number(f64, String),
    Text(String),
    Unavailable(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Definition {
    pub id: &'static str,
    pub title: &'static str,
    pub poll_ms: u32,
    pub provider: Provider,
}

#[derive(Debug, Clone, Copy)]
pub enum Provider {
    Cpu,
    Ram,
    Uptime,
    Disk,
    NetworkRx,
    NetworkTx,
    Clock,
    Unavailable,
}

const NAMES: [(&str, &str); 72] = [
    ("cpu", "CPU utilization"), ("cpu_temp", "CPU temperature"), ("gpu", "GPU utilization"),
    ("gpu_temp", "GPU temperature"), ("vram", "GPU VRAM"), ("ram", "RAM usage"),
    ("uptime", "System uptime"), ("fan", "Fan speed"), ("battery_health", "Battery health"),
    ("disk", "Disk usage"), ("disk_activity", "Disk activity"), ("drive_health", "Drive health"),
    ("upload", "Upload speed"), ("download", "Download speed"), ("latency", "Network latency"),
    ("wifi", "Wi-Fi signal"), ("ip", "Local IP"), ("network_history", "Network history"),
    ("clock", "Clock"), ("world_clock", "World clock"), ("calendar", "Calendar"),
    ("appointments", "Upcoming appointments"), ("todo", "To-do list"), ("notes", "Notes"),
    ("pomodoro", "Pomodoro"), ("stopwatch", "Stopwatch"), ("countdown", "Countdown"),
    ("now_playing", "Now playing"), ("album_art", "Album artwork"), ("visualizer", "Audio visualizer"),
    ("lyrics", "Lyrics"), ("volume", "Volume mixer"), ("brightness", "Brightness"),
    ("bluetooth_battery", "Bluetooth battery"), ("devices", "Connected devices"), ("power_mode", "Power mode"),
    ("recent_files", "Recent files"), ("recent_apps", "Recent apps"), ("favorite_apps", "Favorite apps"),
    ("favorite_folders", "Favorite folders"), ("clipboard", "Clipboard history"), ("downloads", "Download monitor"),
    ("transfers", "File transfers"), ("drop_zone", "Drop zone"), ("recycle_bin", "Recycle Bin"),
    ("weather", "Weather"), ("hourly_weather", "Hourly forecast"), ("weekly_weather", "Weekly forecast"),
    ("air_quality", "Air quality"), ("sun", "Sunrise and sunset"), ("news", "News"),
    ("currency", "Currency"), ("stocks", "Stocks"), ("photos", "Photo slideshow"),
    ("github", "GitHub contributions"), ("repository", "Repository status"), ("terminal", "Terminal"),
    ("local_server", "Local server"), ("docker", "Docker"), ("ai_agent", "AI agent"),
    ("ai_tokens", "AI tokens"), ("local_ai", "Local AI"), ("api_health", "API health"),
    ("notifications", "Notifications"), ("layouts", "Window layouts"), ("workspaces", "Workspaces"),
    ("shortcuts", "Quick shortcuts"), ("automation", "Automation"), ("color_picker", "Color picker"),
    ("screenshot", "Screenshot"), ("screen_recorder", "Screen recorder"), ("alerts", "System alerts"),
];

pub fn catalog() -> Vec<Definition> {
    NAMES
        .iter()
        .map(|(id, title)| Definition {
            id,
            title,
            poll_ms: 1000,
            provider: match *id {
                "cpu" => Provider::Cpu,
                "ram" => Provider::Ram,
                "uptime" => Provider::Uptime,
                "disk" => Provider::Disk,
                "upload" => Provider::NetworkTx,
                "download" => Provider::NetworkRx,
                "clock" => Provider::Clock,
                _ => Provider::Unavailable,
            },
        })
        .collect()
}

pub fn local_time_text() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

pub struct Providers {
    system: System,
    networks: Networks,
    disks: Disks,
}

impl Providers {
    pub fn new() -> Self {
        Self {
            system: System::new_all(),
            networks: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
        }
    }

    pub fn read(&mut self, p: Provider) -> Value {
        match p {
            Provider::Cpu => {
                self.system.refresh_cpu_usage();
                Value::Percent(self.system.global_cpu_usage() as f64)
            }
            Provider::Ram => {
                self.system.refresh_memory();
                let total = self.system.total_memory();
                if total == 0 {
                    Value::Unavailable("memory counters unavailable".into())
                } else {
                    Value::Percent(self.system.used_memory() as f64 * 100.0 / total as f64)
                }
            }
            Provider::Uptime => Value::Number(System::uptime() as f64, "s".into()),
            Provider::Disk => self
                .disks
                .list()
                .first()
                .map(|d| {
                    Value::Percent(
                        d.total_space().saturating_sub(d.available_space()) as f64 * 100.0
                            / d.total_space().max(1) as f64,
                    )
                })
                .unwrap_or_else(|| Value::Unavailable("no drive".into())),
            Provider::NetworkRx | Provider::NetworkTx => {
                self.networks.refresh();
                let n: u64 = self
                    .networks
                    .values()
                    .map(|n| if matches!(p, Provider::NetworkRx) { n.received() } else { n.transmitted() })
                    .sum();
                Value::Number(n as f64, "B/s".into())
            }
            Provider::Clock => Value::Text(local_time_text()),
            Provider::Unavailable => Value::Unavailable("provider not implemented".into()),
        }
    }

    /// Live values for the three graphically rendered widgets: CPU, RAM, Clock.
    pub fn core_cards(&mut self) -> [(String, f32); 3] {
        let cpu = match self.read(Provider::Cpu) {
            Value::Percent(v) => v as f32,
            _ => 0.0,
        };
        let ram = match self.read(Provider::Ram) {
            Value::Percent(v) => v as f32,
            _ => 0.0,
        };
        let t = unsafe { GetLocalTime() };
        let clock = format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond);
        let day_fraction = (t.wHour as f32 * 3600.0 + t.wMinute as f32 * 60.0 + t.wSecond as f32) / 86400.0;
        [
            (format!("{cpu:.0}%"), cpu / 100.0),
            (format!("{ram:.0}%"), ram / 100.0),
            (clock, day_fraction),
        ]
    }
}

impl Default for Providers {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_72_definitions() {
        assert_eq!(catalog().len(), 72);
    }

    #[test]
    fn only_seven_live_providers() {
        assert_eq!(
            catalog().iter().filter(|d| !matches!(d.provider, Provider::Unavailable)).count(),
            7
        );
    }

    #[test]
    fn clock_text_is_hh_mm_ss() {
        let t = local_time_text();
        assert_eq!(t.len(), 8);
        assert_eq!(&t[2..3], ":");
    }

    #[test]
    fn core_cards_fractions_in_range() {
        let mut p = Providers::new();
        for (_, f) in p.core_cards() {
            assert!((0.0..=1.0).contains(&f));
        }
    }
}
