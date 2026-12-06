//! Live process and system telemetry.
//!
//! Data comes from sysinfo (Win32 performance counters underneath). Destructive
//! actions are exposed but never auto-confirmed: the caller must confirm first.

use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

pub struct TaskManager {
    system: System,
}

impl TaskManager {
    pub fn new() -> Self {
        Self {
            system: System::new_all(),
        }
    }

    /// Refreshed snapshot of every visible process.
    pub fn snapshot(&mut self) -> Vec<ProcessInfo> {
        self.system.refresh_processes(ProcessesToUpdate::All);
        self.system
            .processes()
            .iter()
            .map(|(pid, p)| ProcessInfo {
                pid: pid.as_u32(),
                parent: p.parent().map(|x| x.as_u32()),
                name: p.name().to_string_lossy().into_owned(),
                cpu_percent: p.cpu_usage(),
                memory_bytes: p.memory(),
            })
            .collect()
    }

    /// Destructive. The user interface must confirm before calling this.
    pub fn end_process(&mut self, pid: u32) -> bool {
        self.system
            .process(Pid::from_u32(pid))
            .is_some_and(|p| p.kill())
    }

    /// (used, total) physical memory in bytes.
    pub fn memory(&mut self) -> (u64, u64) {
        self.system.refresh_memory();
        (self.system.used_memory(), self.system.total_memory())
    }

    /// Global CPU utilisation percentage across all cores.
    pub fn cpu_percent(&mut self) -> f32 {
        self.system.refresh_cpu_usage();
        self.system.global_cpu_usage()
    }

    /// Per-core CPU utilisation percentages.
    pub fn per_core(&mut self) -> Vec<f32> {
        self.system.refresh_cpu_usage();
        self.system.cpus().iter().map(|c| c.cpu_usage()).collect()
    }
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_contains_current_process() {
        let mut tm = TaskManager::new();
        let pid = std::process::id();
        assert!(tm.snapshot().iter().any(|p| p.pid == pid));
    }

    #[test]
    fn memory_total_is_non_zero() {
        let mut tm = TaskManager::new();
        assert!(tm.memory().1 > 0);
    }
}
