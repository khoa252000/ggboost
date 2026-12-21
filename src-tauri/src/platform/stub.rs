//! Ban gia lap cho Linux/macOS: chi de compile + chay UI khi dev.
//! Moi thao tac he thong deu tra ve loi "chi ho tro Windows" hoac no-op.

use super::{GameDvrState, PResult};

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
pub fn ifeo_priority_get(_exe: &str) -> PResult<bool> {
    Ok(false)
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
