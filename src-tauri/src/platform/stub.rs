//! Ban gia lap cho Linux/macOS: chi de compile + chay UI khi dev.
//! Moi thao tac he thong deu tra ve loi "chi ho tro Windows" hoac no-op.

use super::{GameDvrState, PResult, RawProc};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const NA: &str = "Chỉ hỗ trợ Windows";

pub fn is_elevated() -> bool {
    false
}
pub fn relaunch_as_admin() -> PResult<()> {
    Err(NA.into())
}
pub fn post_close_to_windows(_pids: &[u32]) -> usize {
    0
}
pub fn launch_unelevated(_exe: &str) -> PResult<()> {
    Err(NA.into())
}
pub fn power_get_active() -> PResult<String> {
    Err(NA.into())
}
pub fn power_set_active(_guid: &str) -> PResult<()> {
    Err(NA.into())
}
pub fn power_list() -> PResult<Vec<String>> {
    Err(NA.into())
}
pub fn power_duplicate(_template: &str) -> PResult<String> {
    Err(NA.into())
}
pub fn service_is_running(_name: &str) -> PResult<bool> {
    Err(NA.into())
}
pub fn service_stop(_name: &str) -> PResult<()> {
    Err(NA.into())
}
pub fn service_start(_name: &str) -> PResult<()> {
    Err(NA.into())
}
pub fn game_dvr_get() -> PResult<GameDvrState> {
    Err(NA.into())
}
pub fn game_dvr_disable() -> PResult<()> {
    Err(NA.into())
}
pub fn game_dvr_restore(_s: &GameDvrState) -> PResult<()> {
    Err(NA.into())
}
pub fn ifeo_priority_set(_exe: &str, _enabled: bool) -> PResult<()> {
    Err(NA.into())
}
pub fn purge_standby_memory() -> PResult<()> {
    Err(NA.into())
}
pub fn flush_dns() -> PResult<()> {
    Err(NA.into())
}
pub fn autostart_set(_enabled: bool) -> PResult<()> {
    Err(NA.into())
}

// Process: tren OS dev dung sysinfo (khong co Vanguard de lo)
pub fn enum_processes() -> Vec<RawProc> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes()
        .iter()
        .map(|(pid, p)| RawProc { pid: pid.as_u32(), name: p.name().to_string_lossy().to_string() })
        .collect()
}

pub fn in_current_session(_pid: u32) -> bool {
    true
}

pub struct ProcHandle {
    pub pid: u32,
}

impl ProcHandle {
    pub fn open(pid: u32, _terminate: bool) -> Option<Self> {
        Some(Self { pid })
    }
    fn with<T>(&self, f: impl FnOnce(&sysinfo::Process) -> T) -> Option<T> {
        let mut sys = System::new();
        let pid = Pid::from_u32(self.pid);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::everything());
        sys.process(pid).map(f)
    }
    pub fn exe_path(&self) -> Option<String> {
        self.with(|p| p.exe().map(|e| e.to_string_lossy().to_string())).flatten()
    }
    pub fn memory_mb(&self) -> u64 {
        self.with(|p| p.memory() / 1024 / 1024).unwrap_or(0)
    }
    pub fn is_alive(&self) -> bool {
        self.with(|_| ()).is_some()
    }
    pub fn terminate(&self) -> bool {
        self.with(|p| p.kill()).unwrap_or(false)
    }
}
