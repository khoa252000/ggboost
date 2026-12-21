//! Cau hinh nguoi dung: profiles, trigger, tuy chon chung.
//! Luu tai %APPDATA%/com.ggboost.app/config.json

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Chi bat khi bam nut / phim tat
    Manual,
    /// Tu bat khi mo client LoL (LeagueClientUx.exe)
    OnClient,
    /// Tu bat khi vao tran (League of Legends.exe)
    OnMatch,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    /// Khong doi power plan
    Keep,
    /// High Performance
    High,
    /// Ultimate Performance (tu tao neu chua co, fallback High)
    Ultimate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Ten file exe se bi dong (khong phan biet hoa thuong), vd "chrome.exe"
    pub close_apps: Vec<String>,
    /// Ten service Windows se tam dung, vd "wuauserv"
    pub stop_services: Vec<String>,
    pub power_mode: PowerMode,
    /// Tat Xbox Game Bar / Game DVR trong luc choi
    pub disable_game_dvr: bool,
    /// Don standby memory list (giong RAMMap "Empty Standby List")
    pub purge_standby_memory: bool,
    /// Flush DNS cache truoc khi choi
    pub flush_dns: bool,
    /// Giay cho app tu dong (WM_CLOSE) truoc khi kill
    pub graceful_timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub active_profile: String,
    pub profiles: Vec<Profile>,
    pub trigger: Trigger,
    /// Mo lai cac app da dong sau khi ket thuc boost
    pub relaunch_apps: bool,
    /// Dat CPU priority High cho game qua registry IFEO (an toan voi Vanguard)
    pub game_priority_high: bool,
    /// Khoi dong cung Windows (Task Scheduler, quyen cao nhat)
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub notifications: bool,
    /// Phim tat bat/tat boost
    pub hotkey: String,
    /// Host:port de do ping (TCP connect)
    pub ping_target: String,
    pub language: String,
    /// GUID cua power plan Ultimate da tao (de khong tao trung)
    #[serde(default)]
    pub ultimate_plan_guid: Option<String>,
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// App launcher/updater/dong bo - an toan de dong
const LIGHT_APPS: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "EpicGamesLauncher.exe",
    "EADesktop.exe",
    "Battle.net.exe",
    "OneDrive.exe",
    "Dropbox.exe",
    "GoogleDriveFS.exe",
    "Teams.exe",
    "ms-teams.exe",
    "Skype.exe",
    "AdobeCollabSync.exe",
    "Creative Cloud.exe",
    "CCXProcess.exe",
    "utorrent.exe",
    "qbittorrent.exe",
    "BitTorrent.exe",
    "IDMan.exe",
];

/// App nang cua dev / van phong
const BALANCED_APPS: &[&str] = &[
    "Docker Desktop.exe",
    "com.docker.backend.exe",
    "vmmem.exe",
    "Postman.exe",
    "slack.exe",
    "WINWORD.EXE",
    "EXCEL.EXE",
    "POWERPNT.EXE",
    "Photoshop.exe",
    "Figma.exe",
];

/// Trinh duyet, chat, IDE - dong het
const HARDCORE_APPS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "browser.exe", // Coc Coc
    "opera.exe",
    "brave.exe",
    "Zalo.exe",
    "Telegram.exe",
    "Messenger.exe",
    "Code.exe",
    "Cursor.exe",
    "idea64.exe",
    "webstorm64.exe",
];

impl Default for AppConfig {
    fn default() -> Self {
        let light: Vec<String> = s(LIGHT_APPS);
        let mut balanced = light.clone();
        balanced.extend(s(BALANCED_APPS));
        let mut hardcore = balanced.clone();
        hardcore.extend(s(HARDCORE_APPS));

        let profiles = vec![
            Profile {
                id: "light".into(),
                name: "Nhẹ".into(),
                description: "Đóng launcher, app đồng bộ, torrent. Bật power plan High.".into(),
                close_apps: light,
                stop_services: s(&["wuauserv", "BITS"]),
                power_mode: PowerMode::High,
                disable_game_dvr: true,
                purge_standby_memory: false,
                flush_dns: false,
                graceful_timeout_secs: 5,
            },
            Profile {
                id: "balanced".into(),
                name: "Cân bằng".into(),
                description: "Thêm app dev/văn phòng, dừng service nền, dọn RAM standby.".into(),
                close_apps: balanced,
                stop_services: s(&["wuauserv", "BITS", "WSearch", "SysMain", "DiagTrack", "DoSvc"]),
                power_mode: PowerMode::Ultimate,
                disable_game_dvr: true,
                purge_standby_memory: true,
                flush_dns: true,
                graceful_timeout_secs: 5,
            },
            Profile {
                id: "hardcore".into(),
                name: "Hardcore".into(),
                description: "Đóng cả trình duyệt, Zalo, Telegram, IDE. Tối đa tài nguyên cho game.".into(),
                close_apps: hardcore,
                stop_services: s(&[
                    "wuauserv", "BITS", "WSearch", "SysMain", "DiagTrack", "DoSvc", "Spooler",
                    "MapsBroker", "WerSvc",
                ]),
                power_mode: PowerMode::Ultimate,
                disable_game_dvr: true,
                purge_standby_memory: true,
                flush_dns: true,
                graceful_timeout_secs: 4,
            },
        ];
        Self {
            active_profile: "balanced".into(),
            profiles,
            trigger: Trigger::OnClient,
            relaunch_apps: true,
            game_priority_high: true,
            start_with_windows: false,
            start_minimized: true,
            notifications: true,
            hotkey: "CommandOrControl+Alt+B".into(),
            ping_target: "8.8.8.8:53".into(),
            language: "vi".into(),
            ultimate_plan_guid: None,
        }
    }
}

impl AppConfig {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(txt) => serde_json::from_str(&txt).unwrap_or_else(|e| {
                log::warn!("config hong ({e}), dung mac dinh");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn active(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile)
            .or_else(|| self.profiles.first())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profiles_are_nested() {
        let c = AppConfig::default();
        assert_eq!(c.profiles.len(), 3);
        assert!(c.profiles[2].close_apps.len() > c.profiles[1].close_apps.len());
        assert_eq!(c.active().unwrap().id, "balanced");
    }

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join("ggboost_test_cfg");
        let p = dir.join("config.json");
        let c = AppConfig::default();
        c.save(&p).unwrap();
        let c2 = AppConfig::load(&p);
        assert_eq!(c2.profiles.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}
