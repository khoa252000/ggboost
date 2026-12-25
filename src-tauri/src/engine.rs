//! Engine boost / restore. Moi buoc doc lap: buoc nao loi thi ghi lai,
//! cac buoc khac van chay. Snapshot duoc ghi ra disk TRUOC moi thay doi
//! de neu app crash thi lan sau van khoi phuc duoc.

use crate::config::{AppConfig, PowerMode, Profile};
use crate::platform::{self, GameDvrState, ProcHandle, RawProc, PLAN_HIGH, PLAN_ULTIMATE_TEMPLATE};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

/// Process KHONG BAO GIO dong (va khong bao gio mo handle toi).
pub const PROTECTED: &[&str] = &[
    // Windows
    "system", "registry", "idle", "secure system", "memory compression", "smss.exe", "csrss.exe",
    "wininit.exe", "winlogon.exe", "logonui.exe", "services.exe", "lsass.exe", "lsaiso.exe",
    "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe",
    "textinputhost.exe", "audiodg.exe", "conhost.exe", "taskhostw.exe", "runtimebroker.exe",
    "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "spoolsv.exe",
    "wudfhost.exe", "dllhost.exe", "taskmgr.exe",
    // Tro nang
    "narrator.exe", "magnify.exe", "osk.exe",
    // Bo go tieng Viet
    "unikeynt.exe", "unikey.exe", "evkey64.exe", "evkey.exe", "openkey.exe",
    // Antivirus
    "msmpeng.exe", "mpdefendercoreservice.exe", "nissrv.exe", "securityhealthservice.exe",
    "securityhealthsystray.exe", "avp.exe", "avpui.exe", "ekrn.exe", "egui.exe", "avastsvc.exe",
    "avastui.exe", "avgsvc.exe", "mbamservice.exe", "bkavservice.exe", "bkavhome.exe",
    "bkavsystemserver.exe",
    // Driver GPU / am thanh
    "nvcontainer.exe", "nvdisplay.container.exe", "nvidia share.exe", "radeonsoftware.exe",
    "amdrsserv.exe", "atieclxx.exe", "atiesrxx.exe", "rtkauduservice64.exe", "nahimicsvc64.exe",
    "nahimicsvc32.exe",
    // Riot / Vanguard / LoL (them luat tien to ben duoi)
    "vgc.exe", "vgtray.exe", "vgm.exe", "riot client.exe", "riotclientservices.exe",
    "riotclientux.exe", "riotclientuxrender.exe", "riotclientcrashhandler.exe", "leagueclient.exe",
    "leagueclientux.exe", "leagueclientuxrender.exe", "league of legends.exe",
    "leaguecrashhandler.exe", "leaguecrashhandler64.exe", "valorant-win64-shipping.exe",
    // Ban than (UI chay trong WebView2)
    "ggboost.exe", "msedgewebview2.exe",
];

/// Tien to ten luon duoc bao ve (moi ban client Riot co the doi ten exe)
const PROTECTED_PREFIXES: &[&str] = &["riot", "league", "valorant", "vg", "bkav"];

/// Thu muc luon duoc bao ve (so khop duong dan exe, khong phan biet hoa thuong)
const PROTECTED_PATHS: &[&str] = &[r"c:\windows\", r"\riot games\", r"\riot vanguard\", r"\windows defender\"];

/// App co the dang mo tai lieu chua luu: chi dong lich su, KHONG BAO GIO kill.
pub const SOFT_CLOSE_ONLY: &[&str] = &[
    "winword.exe", "excel.exe", "powerpnt.exe", "onenote.exe", "outlook.exe", "photoshop.exe",
    "illustrator.exe", "afterfx.exe", "premiere pro.exe", "figma.exe", "code.exe", "cursor.exe",
    "idea64.exe", "webstorm64.exe", "pycharm64.exe", "rider64.exe", "devenv.exe", "notepad++.exe",
    "notepad.exe", "obsidian.exe", "blender.exe", "capcut.exe",
];

/// Ten exe qua chung: chi dong khi duong dan chua chuoi nay
const GENERIC_NAMES: &[(&str, &str)] = &[("browser.exe", "coccoc")];

/// Chi nhung service nay duoc phep dung. Tranh nguoi dung (hoac file config bi sua)
/// dung vgc, Audiosrv, firewall, antivirus...
pub const SAFE_SERVICES: &[(&str, &str)] = &[
    ("wuauserv", "Windows Update"),
    ("UsoSvc", "Điều phối Windows Update"),
    ("BITS", "Tải nền (BITS)"),
    ("DoSvc", "Delivery Optimization"),
    ("WSearch", "Windows Search (lập chỉ mục file)"),
    ("SysMain", "SysMain / Superfetch"),
    ("DiagTrack", "Telemetry"),
    ("dmwappushservice", "Telemetry push"),
    ("WerSvc", "Báo lỗi Windows"),
    ("MapsBroker", "Bản đồ offline"),
    ("Spooler", "Máy in"),
    ("Fax", "Fax"),
    ("RetailDemo", "Chế độ demo cửa hàng"),
    ("XblGameSave", "Xbox Live lưu game"),
    ("edgeupdate", "Cập nhật Edge"),
    ("gupdate", "Cập nhật Chrome"),
    ("AdobeARMservice", "Cập nhật Adobe"),
];

pub const GAME_EXE: &str = "League of Legends.exe";
pub const CLIENT_EXES: &[&str] = &["leagueclientux.exe", "leagueclient.exe"];

pub fn is_protected(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    PROTECTED.contains(&n.as_str()) || PROTECTED_PREFIXES.iter().any(|p| n.starts_with(p))
}

pub fn is_protected_path(exe: &str) -> bool {
    let e = exe.to_lowercase();
    PROTECTED_PATHS.iter().any(|p| e.contains(p))
}

pub fn is_soft_close_only(name: &str) -> bool {
    SOFT_CLOSE_ONLY.contains(&name.to_lowercase().as_str())
}

/// Ten generic (vd browser.exe) chi khop khi duong dan dung app mong muon.
pub fn generic_path_ok(name: &str, exe: Option<&str>) -> bool {
    let n = name.to_lowercase();
    match GENERIC_NAMES.iter().find(|(g, _)| *g == n) {
        None => true,
        Some((_, needle)) => exe.map(|e| e.to_lowercase().contains(needle)).unwrap_or(false),
    }
}

pub fn is_safe_service(name: &str) -> bool {
    SAFE_SERVICES.iter().any(|(s, _)| s.eq_ignore_ascii_case(name))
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

impl Snapshot {
    /// Con gi can khoi phuc khong
    pub fn has_pending(&self) -> bool {
        self.prev_power_plan.is_some() || !self.stopped_services.is_empty() || self.prev_game_dvr.is_some()
    }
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
    pub soft_only: bool,
}

fn step(steps: &mut Vec<StepResult>, key: &str, label: &str, res: Result<String, String>) {
    let (ok, detail) = match res {
        Ok(d) => (true, d),
        Err(e) => (false, e),
    };
    if ok {
        log::info!("[{key}] {detail}");
    } else {
        log::warn!("[{key}] LOI: {detail}");
    }
    steps.push(StepResult { key: key.into(), label: label.into(), ok, detail });
}

fn available_mb() -> u64 {
    // Chi doc thong tin bo nho he thong, khong cham process nao
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    s.available_memory() / 1024 / 1024
}

/// Danh sach app dang chay, gom theo ten exe. Process duoc bao ve bi bo qua
/// HOAN TOAN (khong mo handle) de khong bao gio cham vao game / Vanguard.
pub fn list_processes() -> Vec<ProcInfo> {
    let mut map: BTreeMap<String, ProcInfo> = BTreeMap::new();
    for p in platform::enum_processes() {
        if is_protected(&p.name) || !platform::in_current_session(p.pid) {
            continue;
        }
        let Some(h) = ProcHandle::open(p.pid, false) else { continue };
        let exe = h.exe_path();
        if exe.as_deref().map(is_protected_path).unwrap_or(false) {
            continue;
        }
        let e = map.entry(p.name.to_lowercase()).or_insert_with(|| ProcInfo {
            name: p.name.clone(),
            exe: exe.clone(),
            memory_mb: 0,
            count: 0,
            protected: false,
            soft_only: is_soft_close_only(&p.name),
        });
        e.memory_mb += h.memory_mb();
        e.count += 1;
    }
    let mut v: Vec<ProcInfo> = map.into_values().collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.memory_mb));
    v
}

/// Trang thai game: (client dang mo, dang trong tran). Chi so ten, khong mo handle.
pub fn game_state(procs: &[RawProc]) -> (bool, bool) {
    let game_lc = GAME_EXE.to_lowercase();
    let mut client = false;
    let mut game = false;
    for p in procs {
        let n = p.name.to_lowercase();
        if n == game_lc {
            game = true;
        } else if CLIENT_EXES.contains(&n.as_str()) {
            client = true;
        }
    }
    (client, game)
}

/// Ket qua dong app
#[derive(Debug, Default)]
pub struct CloseOutcome {
    pub closed: Vec<ClosedApp>,
    /// App tai lieu con mo sau timeout (bo qua, khong kill)
    pub left_open: Vec<String>,
    pub failed: Vec<String>,
}

/// Dong app theo danh sach: WM_CLOSE truoc, het timeout moi kill (tru app tai lieu).
/// Handle duoc mo ngay luc liet ke va giu toi cuoi -> khong bao gio kill nham PID tai su dung.
fn close_apps(targets: &[String], timeout: Duration) -> CloseOutcome {
    let wanted: HashSet<String> = targets
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty() && !is_protected(t))
        .collect();
    let mut out = CloseOutcome::default();
    if wanted.is_empty() {
        return out;
    }

    // name_lc -> (ClosedApp, handles)
    let mut groups: BTreeMap<String, (ClosedApp, Vec<ProcHandle>)> = BTreeMap::new();
    for p in platform::enum_processes() {
        let lname = p.name.to_lowercase();
        if !wanted.contains(&lname) || !platform::in_current_session(p.pid) {
            continue;
        }
        let Some(h) = ProcHandle::open(p.pid, true) else { continue };
        let exe = h.exe_path();
        if exe.as_deref().map(is_protected_path).unwrap_or(false) || !generic_path_ok(&p.name, exe.as_deref()) {
            continue;
        }
        let mem = h.memory_mb();
        let g = groups.entry(lname).or_insert_with(|| {
            (ClosedApp { name: p.name.clone(), exe: exe.clone(), memory_mb: 0 }, Vec::new())
        });
        g.0.memory_mb += mem;
        g.1.push(h);
    }
    if groups.is_empty() {
        return out;
    }

    // 1) Dong lich su
    let pids: Vec<u32> = groups.values().flat_map(|(_, hs)| hs.iter().map(|h| h.pid)).collect();
    platform::post_close_to_windows(&pids);
    let deadline = Instant::now() + timeout;
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let alive = groups.values().any(|(_, hs)| hs.iter().any(|h| h.is_alive()));
        if !alive || Instant::now() >= deadline {
            break;
        }
    }

    // 2) Phan con lai: kill, tru app tai lieu
    for (lname, (app, handles)) in groups {
        let still: Vec<&ProcHandle> = handles.iter().filter(|h| h.is_alive()).collect();
        if still.is_empty() {
            out.closed.push(app);
            continue;
        }
        if is_soft_close_only(&lname) {
            out.left_open.push(app.name.clone());
            continue;
        }
        let ok = still.iter().all(|h| h.terminate());
        if ok {
            out.closed.push(app);
        } else {
            out.failed.push(app.name.clone());
        }
    }
    out
}

fn apply_power(cfg: &mut AppConfig, mode: PowerMode) -> Result<(String, String), String> {
    let target = match mode {
        PowerMode::Keep => return Err("Giữ nguyên".into()),
        PowerMode::High => PLAN_HIGH.to_string(),
        PowerMode::Ultimate => {
            let existing = platform::power_list()?;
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
    let label = if target == PLAN_HIGH { "High Performance" } else { "Ultimate Performance" };
    Ok((target, label.into()))
}

/// Ghi snapshot atomic (tmp + rename).
pub fn save_snapshot(path: &Path, snap: &Snapshot) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let txt = serde_json::to_string_pretty(snap).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, txt).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn persist(path: &Path, snap: &Snapshot) {
    if let Err(e) = save_snapshot(path, snap) {
        log::error!("Khong ghi duoc snapshot: {e}");
    }
}

/// Doc snapshot. File hong thi doi ten thanh .corrupt (giu lai de debug) va bao loi.
pub fn load_snapshot(path: &Path) -> Result<Option<Snapshot>, String> {
    let txt = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    match serde_json::from_str(&txt) {
        Ok(s) => Ok(Some(s)),
        Err(e) => {
            let _ = std::fs::rename(path, path.with_extension("json.corrupt"));
            Err(format!("File khôi phục bị hỏng ({e})"))
        }
    }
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
    persist(snap_path, &snap);

    // Power plan: ghi plan cu vao snapshot TRUOC khi doi
    if profile.power_mode != PowerMode::Keep {
        let r = platform::power_get_active().and_then(|prev| {
            let (target, label) = apply_power(cfg, profile.power_mode)?;
            if target == prev {
                return Ok(format!("Đang ở {label} sẵn"));
            }
            snap.prev_power_plan = Some(prev);
            persist(snap_path, &snap);
            match platform::power_set_active(&target) {
                Ok(_) => Ok(format!("Đã chuyển sang {label}")),
                Err(e) => {
                    snap.prev_power_plan = None;
                    persist(snap_path, &snap);
                    Err(e)
                }
            }
        });
        step(&mut steps, "power", "Power plan", r);
    }

    // Game DVR
    if profile.disable_game_dvr {
        let r = platform::game_dvr_get().and_then(|prev| {
            snap.prev_game_dvr = Some(prev);
            persist(snap_path, &snap);
            platform::game_dvr_disable().map(|_| "Đã tắt Game Bar / Game DVR".to_string())
        });
        step(&mut steps, "game_dvr", "Xbox Game DVR", r);
    }

    // Dong app
    let o = close_apps(&profile.close_apps, Duration::from_secs(profile.graceful_timeout_secs.clamp(1, 30)));
    let mb: u64 = o.closed.iter().map(|c| c.memory_mb).sum();
    let names: Vec<String> = o.closed.iter().map(|c| c.name.clone()).collect();
    let mut msg = if names.is_empty() {
        "Không có app nào cần đóng".to_string()
    } else {
        format!("Đã đóng {} app (~{mb} MB): {}", names.len(), names.join(", "))
    };
    if !o.left_open.is_empty() {
        msg.push_str(&format!(
            ". Giữ lại vì có thể chưa lưu: {} — hãy lưu rồi tự đóng",
            o.left_open.join(", ")
        ));
    }
    if !o.failed.is_empty() {
        msg.push_str(&format!(". Không đóng được: {}", o.failed.join(", ")));
    }
    snap.closed_apps = o.closed;
    persist(snap_path, &snap);
    step(&mut steps, "apps", "Đóng ứng dụng", Ok(msg));

    // Services: chi service trong allowlist; ghi vao snapshot TRUOC khi dung
    if !profile.stop_services.is_empty() {
        let mut stopped = Vec::new();
        let mut errors = Vec::new();
        let mut skipped = Vec::new();
        for svc in &profile.stop_services {
            if !is_safe_service(svc) {
                skipped.push(svc.clone());
                continue;
            }
            match platform::service_is_running(svc) {
                Ok(true) => {
                    // Du stop loi van giu trong danh sach: restore chi bat lai neu no dang tat
                    snap.stopped_services.push(svc.clone());
                    persist(snap_path, &snap);
                    match platform::service_stop(svc) {
                        Ok(_) => stopped.push(svc.clone()),
                        Err(e) => errors.push(e),
                    }
                }
                Ok(false) => {}
                Err(e) => errors.push(e),
            }
        }
        let mut m = if stopped.is_empty() {
            "Các service đã dừng sẵn".to_string()
        } else {
            format!("Đã dừng: {}", stopped.join(", "))
        };
        if !skipped.is_empty() {
            m.push_str(&format!(" | Bỏ qua (không nằm trong danh sách an toàn): {}", skipped.join(", ")));
        }
        let r = if !errors.is_empty() && stopped.is_empty() {
            Err(errors.join("; "))
        } else {
            if !errors.is_empty() {
                m.push_str(&format!(" | Lỗi: {}", errors.join("; ")));
            }
            Ok(m)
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
    persist(snap_path, &snap);

    (snap, Report { steps, duration_ms: t0.elapsed().as_millis() })
}

/// Khoi phuc theo snapshot. Tra ve snapshot "con lai" gom cac muc khoi phuc loi
/// (da duoc ghi ra disk de lan mo sau thu lai), hoac None neu xong het.
pub fn restore(snap: &Snapshot, relaunch: bool, snap_path: &Path) -> (Report, Option<Snapshot>) {
    let t0 = Instant::now();
    let mut steps = Vec::new();
    let mut remaining = snap.clone();
    remaining.closed_apps.clear();

    if let Some(plan) = &snap.prev_power_plan {
        let r = platform::power_set_active(plan);
        if r.is_ok() {
            remaining.prev_power_plan = None;
        }
        step(&mut steps, "power", "Power plan", r.map(|_| "Đã trả lại power plan cũ".into()));
    }
    if let Some(dvr) = &snap.prev_game_dvr {
        let r = platform::game_dvr_restore(dvr);
        if r.is_ok() {
            remaining.prev_game_dvr = None;
        }
        step(&mut steps, "game_dvr", "Xbox Game DVR", r.map(|_| "Đã khôi phục cài đặt Game DVR".into()));
    }
    if !snap.stopped_services.is_empty() {
        let mut failed = Vec::new();
        let mut errs = Vec::new();
        for s in &snap.stopped_services {
            // File snapshot nam trong %APPDATA% nen co the bi sua: chi bat service an toan
            if !is_safe_service(s) {
                continue;
            }
            if let Err(e) = platform::service_start(s) {
                failed.push(s.clone());
                errs.push(e);
            }
        }
        remaining.stopped_services = failed;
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

    let report = Report { steps, duration_ms: t0.elapsed().as_millis() };
    if remaining.has_pending() {
        persist(snap_path, &remaining);
        (report, Some(remaining))
    } else {
        let _ = std::fs::remove_file(snap_path);
        (report, None)
    }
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

    fn snap() -> Snapshot {
        Snapshot {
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
        }
    }

    #[test]
    fn riot_vanguard_and_system_are_protected() {
        for n in [
            "League of Legends.exe", "VGC.EXE", "explorer.exe", "Riot Client.exe", "RiotClientNew.exe",
            "LeagueClientUx.exe", "UniKeyNT.exe", "EVKey64.exe", "avp.exe", "BkavHome.exe",
            "msedgewebview2.exe", "Memory Compression",
        ] {
            assert!(is_protected(n), "{n} phai duoc bao ve");
        }
        assert!(!is_protected("chrome.exe"));
        assert!(!is_protected("Zalo.exe"));
    }

    #[test]
    fn protected_paths() {
        assert!(is_protected_path(r"C:\Windows\System32\foo.exe"));
        assert!(is_protected_path(r"D:\Riot Games\League of Legends\x.exe"));
        assert!(!is_protected_path(r"C:\Program Files\Google\Chrome\chrome.exe"));
    }

    #[test]
    fn default_profiles_never_target_protected() {
        let c = AppConfig::default();
        for p in &c.profiles {
            for a in &p.close_apps {
                assert!(!is_protected(a), "{a} nam trong profile {}", p.id);
            }
            for s in &p.stop_services {
                assert!(is_safe_service(s), "service {s} khong an toan trong profile {}", p.id);
            }
        }
    }

    #[test]
    fn office_apps_are_soft_close_only() {
        for n in ["WINWORD.EXE", "excel.exe", "Code.exe", "Photoshop.exe"] {
            assert!(is_soft_close_only(n));
        }
        assert!(!is_soft_close_only("chrome.exe"));
    }

    #[test]
    fn generic_browser_exe_requires_coccoc_path() {
        assert!(generic_path_ok(
            "browser.exe",
            Some(r"C:\Users\a\AppData\Local\CocCoc\Browser\Application\browser.exe")
        ));
        assert!(!generic_path_ok("browser.exe", Some(r"C:\Program Files\Yandex\browser.exe")));
        assert!(!generic_path_ok("browser.exe", None));
        assert!(generic_path_ok("chrome.exe", None));
    }

    #[test]
    fn dangerous_services_are_blocked() {
        for s in ["vgc", "Audiosrv", "mpssvc", "BFE", "EventLog", "WinDefend"] {
            assert!(!is_safe_service(s), "{s} khong duoc phep dung");
        }
        assert!(is_safe_service("WUAUSERV"));
    }

    #[test]
    fn snapshot_roundtrip_and_corrupt_file() {
        let dir = std::env::temp_dir().join(format!("ggboost_snap_{}", std::process::id()));
        let p = dir.join("snapshot.json");
        save_snapshot(&p, &snap()).unwrap();
        let l = load_snapshot(&p).unwrap().unwrap();
        assert_eq!(l.stopped_services, vec!["wuauserv"]);
        assert!(l.has_pending());

        std::fs::write(&p, "{ hong").unwrap();
        assert!(load_snapshot(&p).is_err());
        assert!(!p.exists(), "file hong phai duoc doi ten");
        assert!(p.with_extension("json.corrupt").exists());
        assert!(load_snapshot(&p).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn has_pending_detects_empty() {
        let mut s = snap();
        s.prev_power_plan = None;
        s.stopped_services.clear();
        s.prev_game_dvr = None;
        assert!(!s.has_pending());
    }

    #[test]
    fn game_state_by_name_only() {
        let procs = vec![
            RawProc { pid: 1, name: "LeagueClientUx.exe".into() },
            RawProc { pid: 2, name: "chrome.exe".into() },
        ];
        assert_eq!(game_state(&procs), (true, false));
        let procs = vec![RawProc { pid: 3, name: "League of Legends.exe".into() }];
        assert_eq!(game_state(&procs), (false, true));
    }
}
