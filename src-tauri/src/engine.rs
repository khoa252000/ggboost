//! Engine boost / restore. Moi buoc doc lap: buoc nao loi thi ghi lai,
//! cac buoc khac van chay. Snapshot duoc ghi ra disk ngay sau moi thay doi
//! de neu app crash thi lan sau van khoi phuc duoc.

use crate::config::{AppConfig, PowerMode, Profile};
use crate::platform::{self, GameDvrState, PLAN_HIGH, PLAN_ULTIMATE_TEMPLATE};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

/// Process KHONG BAO GIO dong, ke ca khi nguoi dung them vao danh sach.
/// Gom he thong Windows, Riot/Vanguard, driver am thanh, antivirus, chinh GG Boost.
pub const PROTECTED: &[&str] = &[
    "system", "registry", "idle", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
    "services.exe", "lsass.exe", "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe",
    "sihost.exe", "ctfmon.exe", "audiodg.exe", "conhost.exe", "taskhostw.exe", "runtimebroker.exe",
    "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "msmpeng.exe",
    "securityhealthservice.exe", "nissrv.exe", "spoolsv.exe", "wudfhost.exe", "dllhost.exe",
    // Riot / Vanguard / LoL
    "vgc.exe", "vgtray.exe", "vgm.exe", "riotclientservices.exe", "riotclientux.exe",
    "riotclientuxrender.exe", "riotclientcrashhandler.exe", "leagueclient.exe",
    "leagueclientux.exe", "leagueclientuxrender.exe", "league of legends.exe", "leaguecrashhandler.exe",
    "leaguecrashhandler64.exe",
    // ban than
    "ggboost.exe",
];

pub const GAME_EXE: &str = "League of Legends.exe";
pub const CLIENT_EXES: &[&str] = &["leagueclientux.exe", "leagueclient.exe"];

pub fn is_protected(name: &str) -> bool {
    let n = name.to_lowercase();
    PROTECTED.contains(&n.as_str())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosedApp {
    pub name: String,
    pub exe: Option<String>,
    pub memory_mb: u64,
}

/// Trang thai truoc khi boost - du de khoi phuc lai nguyen trang.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub started_at: DateTime<Local>,
    pub profile_id: String,
    pub profile_name: String,
    /// "manual" | "auto"
    pub origin: String,
    pub prev_power_plan: Option<String>,
    pub stopped_services: Vec<String>,
    pub closed_apps: Vec<ClosedApp>,
    pub prev_game_dvr: Option<GameDvrState>,
    pub ram_available_before_mb: u64,
    pub ram_freed_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub key: String,
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub steps: Vec<StepResult>,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub started_at: DateTime<Local>,
    pub ended_at: DateTime<Local>,
    pub profile_name: String,
    pub origin: String,
    pub apps_closed: usize,
    pub services_stopped: usize,
    pub ram_freed_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcInfo {
    pub name: String,
    pub exe: Option<String>,
    pub memory_mb: u64,
    pub count: usize,
    pub protected: bool,
}

fn step(steps: &mut Vec<StepResult>, key: &str, label: &str, res: Result<String, String>) {
    let (ok, detail) = match res {
        Ok(d) => (true, d),
        Err(e) => (false, e),
    };
    log::info!("[{key}] ok={ok} {detail}");
    steps.push(StepResult { key: key.into(), label: label.into(), ok, detail });
}

fn new_system() -> System {
    System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::everything()))
}

fn available_mb() -> u64 {
    let mut s = System::new();
    s.refresh_memory();
    s.available_memory() / 1024 / 1024
}

/// Danh sach app dang chay, gom theo ten exe (de nguoi dung chon them vao profile).
pub fn list_processes() -> Vec<ProcInfo> {
    let sys = new_system();
    let mut map: BTreeMap<String, ProcInfo> = BTreeMap::new();
    for p in sys.processes().values() {
        let name = p.name().to_string_lossy().to_string();
        let key = name.to_lowercase();
        let e = map.entry(key).or_insert_with(|| ProcInfo {
            name: name.clone(),
            exe: p.exe().map(|x| x.to_string_lossy().to_string()),
            memory_mb: 0,
            count: 0,
            protected: is_protected(&name),
        });
        e.memory_mb += p.memory() / 1024 / 1024;
        e.count += 1;
    }
    let mut v: Vec<ProcInfo> = map.into_values().collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.memory_mb));
    v
}

/// Trang thai game hien tai: (client dang mo, dang trong tran)
pub fn game_state(sys: &System) -> (bool, bool) {
    let mut client = false;
    let mut game = false;
    let game_lc = GAME_EXE.to_lowercase();
    for p in sys.processes().values() {
        let n = p.name().to_string_lossy().to_lowercase();
        if n == game_lc {
            game = true;
        } else if CLIENT_EXES.contains(&n.as_str()) {
            client = true;
        }
    }
    (client, game)
}

/// Dong cac app theo danh sach: WM_CLOSE truoc, het timeout moi kill.
fn close_apps(targets: &[String], timeout: Duration) -> Result<(Vec<ClosedApp>, Vec<String>), String> {
    let wanted: HashSet<String> = targets
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty() && !is_protected(t))
        .collect();
    if wanted.is_empty() {
        return Ok((vec![], vec![]));
    }

    let mut sys = new_system();
    let mut pids: Vec<u32> = Vec::new();
    let mut found: BTreeMap<String, ClosedApp> = BTreeMap::new();
    for (pid, p) in sys.processes() {
        let name = p.name().to_string_lossy().to_string();
        if wanted.contains(&name.to_lowercase()) {
            pids.push(pid.as_u32());
            let e = found.entry(name.to_lowercase()).or_insert_with(|| ClosedApp {
                name: name.clone(),
                exe: p.exe().map(|x| x.to_string_lossy().to_string()),
                memory_mb: 0,
            });
            e.memory_mb += p.memory() / 1024 / 1024;
        }
    }
    if pids.is_empty() {
        return Ok((vec![], vec![]));
    }

    // 1) Dong lich su
    platform::post_close_to_windows(&pids);
    let deadline = Instant::now() + timeout;
    loop {
        std::thread::sleep(Duration::from_millis(400));
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let alive = pids.iter().any(|pid| sys.process(sysinfo::Pid::from_u32(*pid)).is_some());
        if !alive || Instant::now() >= deadline {
            break;
        }
    }
    // 2) Kill phan con lai
    let mut failed = Vec::new();
    for pid in &pids {
        if let Some(p) = sys.process(sysinfo::Pid::from_u32(*pid)) {
            if !p.kill() {
                failed.push(p.name().to_string_lossy().to_string());
            }
        }
    }
    failed.sort();
    failed.dedup();
    Ok((found.into_values().collect(), failed))
}

fn apply_power(cfg: &mut AppConfig, mode: PowerMode) -> Result<(String, String), String> {
    let prev = platform::power_get_active()?;
    let target = match mode {
        PowerMode::Keep => return Ok((prev.clone(), "Giữ nguyên".into())),
        PowerMode::High => PLAN_HIGH.to_string(),
        PowerMode::Ultimate => {
            let existing = platform::power_list().unwrap_or_default();
            match cfg.ultimate_plan_guid.clone().filter(|g| existing.contains(g)) {
                Some(g) => g,
                None => match platform::power_duplicate(PLAN_ULTIMATE_TEMPLATE) {
                    Ok(g) => {
                        cfg.ultimate_plan_guid = Some(g.clone());
                        g
                    }
                    Err(_) => PLAN_HIGH.to_string(),
                },
            }
        }
    };
    platform::power_set_active(&target)?;
    let label = if target == PLAN_HIGH { "High Performance" } else { "Ultimate Performance" };
    Ok((prev, label.into()))
}

pub fn save_snapshot(path: &Path, snap: &Snapshot) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(txt) = serde_json::to_string_pretty(snap) {
        let _ = std::fs::write(path, txt);
    }
}

pub fn load_snapshot(path: &Path) -> Option<Snapshot> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok())
}

/// Bat che do boost. `cfg` co the bi sua (luu GUID Ultimate) - caller tu save.
pub fn boost(cfg: &mut AppConfig, profile: &Profile, origin: &str, snap_path: &Path) -> (Snapshot, Report) {
    let t0 = Instant::now();
    let mut steps = Vec::new();
    let mut snap = Snapshot {
        started_at: Local::now(),
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        origin: origin.into(),
        prev_power_plan: None,
        stopped_services: vec![],
        closed_apps: vec![],
        prev_game_dvr: None,
        ram_available_before_mb: available_mb(),
        ram_freed_mb: 0,
    };
    save_snapshot(snap_path, &snap);

    // Power plan
    if profile.power_mode != PowerMode::Keep {
        let r = apply_power(cfg, profile.power_mode).map(|(prev, label)| {
            snap.prev_power_plan = Some(prev);
            format!("Đã chuyển sang {label}")
        });
        step(&mut steps, "power", "Power plan", r);
        save_snapshot(snap_path, &snap);
    }

    // Game DVR
    if profile.disable_game_dvr {
        let r = platform::game_dvr_get().and_then(|prev| {
            snap.prev_game_dvr = Some(prev);
            save_snapshot(snap_path, &snap);
            platform::game_dvr_disable().map(|_| "Đã tắt Game Bar / Game DVR".to_string())
        });
        step(&mut steps, "game_dvr", "Xbox Game DVR", r);
    }

    // Dong app
    let r = close_apps(&profile.close_apps, Duration::from_secs(profile.graceful_timeout_secs))
        .map(|(closed, failed)| {
            let mb: u64 = closed.iter().map(|c| c.memory_mb).sum();
            let names: Vec<String> = closed.iter().map(|c| c.name.clone()).collect();
            snap.closed_apps = closed;
            let mut msg = if names.is_empty() {
                "Không có app nào cần đóng".to_string()
            } else {
                format!("Đã đóng {} app (~{mb} MB): {}", names.len(), names.join(", "))
            };
            if !failed.is_empty() {
                msg.push_str(&format!(". Không đóng được: {}", failed.join(", ")));
            }
            msg
        });
    step(&mut steps, "apps", "Đóng ứng dụng", r);
    save_snapshot(snap_path, &snap);

    // Services
    if !profile.stop_services.is_empty() {
        let mut stopped = Vec::new();
        let mut errors = Vec::new();
        for svc in &profile.stop_services {
            match platform::service_is_running(svc) {
                Ok(true) => match platform::service_stop(svc) {
                    Ok(_) => {
                        stopped.push(svc.clone());
                        snap.stopped_services = stopped.clone();
                        save_snapshot(snap_path, &snap);
                    }
                    Err(e) => errors.push(e),
                },
                Ok(false) => {}
                Err(e) => errors.push(e),
            }
        }
        let r = if errors.is_empty() || !stopped.is_empty() {
            let mut m = if stopped.is_empty() {
                "Các service đã dừng sẵn".to_string()
            } else {
                format!("Đã dừng: {}", stopped.join(", "))
            };
            if !errors.is_empty() {
                m.push_str(&format!(" | Lỗi: {}", errors.join("; ")));
            }
            Ok(m)
        } else {
            Err(errors.join("; "))
        };
        step(&mut steps, "services", "Dừng service nền", r);
    }

    if profile.flush_dns {
        step(&mut steps, "dns", "Flush DNS", platform::flush_dns().map(|_| "Đã xoá cache DNS".into()));
    }

    if profile.purge_standby_memory {
        std::thread::sleep(Duration::from_millis(500));
        step(
            &mut steps,
            "ram",
            "Dọn RAM standby",
            platform::purge_standby_memory().map(|_| "Đã dọn standby list".into()),
        );
    }

    std::thread::sleep(Duration::from_millis(800));
    snap.ram_freed_mb = available_mb().saturating_sub(snap.ram_available_before_mb);
    save_snapshot(snap_path, &snap);

    (snap, Report { steps, duration_ms: t0.elapsed().as_millis() })
}

/// Khoi phuc moi thu theo snapshot. Xoa file snapshot khi xong.
pub fn restore(snap: &Snapshot, relaunch: bool, snap_path: &Path) -> Report {
    let t0 = Instant::now();
    let mut steps = Vec::new();

    if let Some(plan) = &snap.prev_power_plan {
        step(
            &mut steps,
            "power",
            "Power plan",
            platform::power_set_active(plan).map(|_| "Đã trả lại power plan cũ".into()),
        );
    }
    if let Some(dvr) = &snap.prev_game_dvr {
        step(
            &mut steps,
            "game_dvr",
            "Xbox Game DVR",
            platform::game_dvr_restore(dvr).map(|_| "Đã khôi phục cài đặt Game DVR".into()),
        );
    }
    if !snap.stopped_services.is_empty() {
        let errs: Vec<String> = snap
            .stopped_services
            .iter()
            .filter_map(|s| platform::service_start(s).err())
            .collect();
        let r = if errs.is_empty() {
            Ok(format!("Đã bật lại: {}", snap.stopped_services.join(", ")))
        } else {
            Err(errs.join("; "))
        };
        step(&mut steps, "services", "Bật lại service", r);
    }
    if relaunch && !snap.closed_apps.is_empty() {
        // Chi mo lai app co cua so chinh (bo qua helper nhu steamwebhelper)
        let mut opened = Vec::new();
        let mut errs = Vec::new();
        let mut seen = HashSet::new();
        for app in &snap.closed_apps {
            let lname = app.name.to_lowercase();
            if lname.contains("helper") || lname.contains("backend") || lname == "vmmem.exe" {
                continue;
            }
            if let Some(exe) = &app.exe {
                if seen.insert(exe.to_lowercase()) {
                    match platform::launch_unelevated(exe) {
                        Ok(_) => opened.push(app.name.clone()),
                        Err(e) => errs.push(e),
                    }
                }
            }
        }
        let r = if errs.is_empty() {
            Ok(format!("Đã mở lại: {}", opened.join(", ")))
        } else {
            Err(errs.join("; "))
        };
        step(&mut steps, "apps", "Mở lại ứng dụng", r);
    }

    let _ = std::fs::remove_file(snap_path);
    Report { steps, duration_ms: t0.elapsed().as_millis() }
}

pub fn session_from(snap: &Snapshot) -> SessionRecord {
    SessionRecord {
        started_at: snap.started_at,
        ended_at: Local::now(),
        profile_name: snap.profile_name.clone(),
        origin: snap.origin.clone(),
        apps_closed: snap.closed_apps.len(),
        services_stopped: snap.stopped_services.len(),
        ram_freed_mb: snap.ram_freed_mb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riot_and_system_are_protected() {
        assert!(is_protected("League of Legends.exe"));
        assert!(is_protected("VGC.EXE"));
        assert!(is_protected("explorer.exe"));
        assert!(!is_protected("chrome.exe"));
    }

    #[test]
    fn default_profiles_never_target_protected() {
        let c = AppConfig::default();
        for p in &c.profiles {
            for a in &p.close_apps {
                assert!(!is_protected(a), "{a} nam trong profile {}", p.id);
            }
        }
    }

    #[test]
    fn snapshot_roundtrip() {
        let p = std::env::temp_dir().join("ggboost_snap_test.json");
        let s = Snapshot {
            started_at: Local::now(),
            profile_id: "x".into(),
            profile_name: "X".into(),
            origin: "manual".into(),
            prev_power_plan: Some(PLAN_HIGH.into()),
            stopped_services: vec!["wuauserv".into()],
            closed_apps: vec![],
            prev_game_dvr: Some(GameDvrState { game_dvr_enabled: Some(1), app_capture_enabled: None }),
            ram_available_before_mb: 1000,
            ram_freed_mb: 10,
        };
        save_snapshot(&p, &s);
        let l = load_snapshot(&p).unwrap();
        assert_eq!(l.stopped_services, vec!["wuauserv"]);
        let _ = std::fs::remove_file(p);
    }
}
