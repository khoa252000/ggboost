mod config;
mod engine;
mod platform;

use config::{AppConfig, Trigger};
use engine::{Report, SessionRecord, Snapshot};
use serde::Serialize;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use sysinfo::System;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const MAX_SESSIONS: usize = 200;
/// So lan poll lien tiep khong thay game truoc khi tu khoi phuc (~2s/poll)
const RESTORE_AFTER_POLLS: u32 = 3;

struct Paths {
    config: PathBuf,
    snapshot: PathBuf,
    sessions: PathBuf,
}

pub struct AppState {
    cfg: Mutex<AppConfig>,
    snapshot: Mutex<Option<Snapshot>>,
    last_report: Mutex<Option<Report>>,
    busy: AtomicBool,
    /// Nguoi dung tat boost trong phien tu dong -> khong tu bat lai cho toi khi thoat game
    suppress_auto: AtomicBool,
    client_running: AtomicBool,
    game_running: AtomicBool,
    missing_polls: AtomicU32,
    hotkey_paused: AtomicBool,
    ping_in_flight: AtomicBool,
    last_ping: Mutex<Option<u32>>,
    stats_sys: Mutex<System>,
    toggle_item: Mutex<Option<MenuItem<Wry>>>,
    paths: Paths,
}

/// Khoa mutex, bo qua poison (panic o thread khac khong lam app chet theo)
fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Co "dang xu ly" lay bang compare-exchange, tu tra lai khi ra khoi scope.
/// Phai lay TRUOC khi kiem tra snapshot de hai lan boost/restore khong chen nhau.
struct BusyGuard<'a>(&'a AtomicBool);

impl<'a> BusyGuard<'a> {
    fn try_take(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Self(flag))
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone)]
struct Status {
    boosting: bool,
    busy: bool,
    snapshot: Option<Snapshot>,
    last_report: Option<Report>,
    elevated: bool,
    client_running: bool,
    game_running: bool,
    auto_suppressed: bool,
    is_windows: bool,
}

#[derive(Serialize)]
struct Stats {
    cpu_percent: f32,
    ram_used_mb: u64,
    ram_total_mb: u64,
    ping_ms: Option<u32>,
    client_running: bool,
    game_running: bool,
}

#[derive(Serialize)]
struct ServiceInfo {
    name: &'static str,
    label: &'static str,
}

// ------------------------------------------------------------------ helpers

fn status_of(st: &AppState) -> Status {
    let snapshot = lk(&st.snapshot).clone();
    Status {
        boosting: snapshot.is_some(),
        busy: st.busy.load(Ordering::SeqCst),
        snapshot,
        last_report: lk(&st.last_report).clone(),
        elevated: platform::is_elevated(),
        client_running: st.client_running.load(Ordering::SeqCst),
        game_running: st.game_running.load(Ordering::SeqCst),
        auto_suppressed: st.suppress_auto.load(Ordering::SeqCst),
        is_windows: cfg!(windows),
    }
}

fn emit_status(app: &AppHandle) {
    let st = app.state::<AppState>();
    let s = status_of(&st);
    if let Some(item) = lk(&st.toggle_item).as_ref() {
        let _ = item.set_text(if s.boosting { "Tắt Boost" } else { "Bật Boost" });
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if s.boosting { "GG Boost — đang Boost" } else { "GG Boost" }));
    }
    let _ = app.emit("status", s);
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let enabled = lk(&app.state::<AppState>().cfg).notifications;
    if enabled {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

fn save_cfg(st: &AppState) {
    let cfg = lk(&st.cfg).clone();
    if let Err(e) = cfg.save(&st.paths.config) {
        log::error!("luu config loi: {e}");
    }
}

fn load_sessions(st: &AppState) -> Vec<SessionRecord> {
    std::fs::read_to_string(&st.paths.sessions)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn push_session(st: &AppState, rec: SessionRecord) {
    let mut v = load_sessions(st);
    v.insert(0, rec);
    v.truncate(MAX_SESSIONS);
    if let Ok(t) = serde_json::to_string(&v) {
        let _ = std::fs::write(&st.paths.sessions, t);
    }
}

fn do_boost(app: &AppHandle, origin: &str) -> Result<Report, String> {
    let st = app.state::<AppState>();
    let guard = BusyGuard::try_take(&st.busy).ok_or("Đang xử lý, chờ chút")?;
    if lk(&st.snapshot).is_some() {
        return Err("Đang Boost rồi".into());
    }
    emit_status(app);
    log::info!("Bat dau Boost ({origin})");
    let mut cfg = lk(&st.cfg).clone();
    let result = match cfg.active().cloned() {
        None => Err("Chưa có profile nào".to_string()),
        Some(profile) => {
            let (snap, report) = engine::boost(&mut cfg, &profile, origin, &st.paths.snapshot);
            lk(&st.cfg).ultimate_plan_guid = cfg.ultimate_plan_guid.clone();
            save_cfg(&st);
            let msg = format!(
                "Profile {}: đóng {} app, dừng {} service, giải phóng ~{} MB RAM",
                snap.profile_name,
                snap.closed_apps.len(),
                snap.stopped_services.len(),
                snap.ram_freed_mb
            );
            *lk(&st.snapshot) = Some(snap);
            *lk(&st.last_report) = Some(report.clone());
            notify(app, "GG Boost đã bật", &msg);
            Ok(report)
        }
    };
    drop(guard);
    emit_status(app);
    result
}

fn do_restore(app: &AppHandle) -> Result<Report, String> {
    let st = app.state::<AppState>();
    let guard = BusyGuard::try_take(&st.busy).ok_or("Đang xử lý, chờ chút")?;
    let snap = lk(&st.snapshot).clone().ok_or("Chưa Boost")?;
    emit_status(app);
    log::info!("Bat dau khoi phuc");
    let relaunch = lk(&st.cfg).relaunch_apps;
    let (report, remaining) = engine::restore(&snap, relaunch, &st.paths.snapshot);
    push_session(&st, engine::session_from(&snap));
    match remaining {
        None => {
            *lk(&st.snapshot) = None;
            notify(app, "GG Boost đã tắt", "Máy đã được trả về trạng thái trước khi Boost");
        }
        Some(mut rest) => {
            // Giu lai de nguoi dung bam "Tat Boost" thu lai; khong de watcher tu lap lai
            rest.origin = "manual".into();
            let _ = engine::save_snapshot(&st.paths.snapshot, &rest);
            *lk(&st.snapshot) = Some(rest);
            notify(
                app,
                "GG Boost: chưa khôi phục xong",
                "Một vài mục chưa trả lại được. Mở GG Boost và bấm TẮT BOOST để thử lại.",
            );
        }
    }
    *lk(&st.last_report) = Some(report.clone());
    drop(guard);
    emit_status(app);
    Ok(report)
}

fn toggle(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let snap_origin = lk(&st.snapshot).as_ref().map(|s| s.origin.clone());
        let r = match snap_origin {
            Some(origin) => {
                if origin == "auto" {
                    st.suppress_auto.store(true, Ordering::SeqCst);
                }
                do_restore(&app)
            }
            None => do_boost(&app, "manual"),
        };
        if let Err(e) = r {
            log::warn!("toggle: {e}");
        }
    });
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if hotkey.trim().is_empty() {
        return Ok(());
    }
    gs.register(hotkey).map_err(|e| format!("Phím tắt '{hotkey}' không hợp lệ hoặc đã bị app khác dùng: {e}"))
}

fn ping(target: &str) -> Option<u32> {
    let addr = target.to_socket_addrs().ok()?.next()?;
    let t = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).ok()?;
    Some(t.elapsed().as_millis() as u32)
}

/// Ap dung cac thay doi can cham he thong khi config doi. Tra ve canh bao.
fn apply_side_effects(app: &AppHandle, old: &AppConfig, new: &AppConfig) -> Vec<String> {
    let st = app.state::<AppState>();
    let mut warnings = Vec::new();
    if old.hotkey != new.hotkey && !st.hotkey_paused.load(Ordering::SeqCst) {
        if let Err(e) = register_hotkey(app, &new.hotkey) {
            warnings.push(e);
            let _ = register_hotkey(app, &old.hotkey);
        }
    }
    if old.start_with_windows != new.start_with_windows {
        if let Err(e) = platform::autostart_set(new.start_with_windows) {
            warnings.push(format!("Khởi động cùng Windows: {e}"));
        }
    }
    if old.game_priority_high != new.game_priority_high {
        if let Err(e) = platform::ifeo_priority_set(engine::GAME_EXE, new.game_priority_high) {
            warnings.push(format!("Ưu tiên CPU cho game: {e}"));
        }
    }
    // Dang auto-boost ma chuyen sang "bam tay": phien hien tai thanh phien bam tay,
    // nguoi dung tu tat (truoc day se khong bao gio duoc tu khoi phuc)
    if old.trigger != new.trigger && new.trigger == Trigger::Manual {
        let mut snap = lk(&st.snapshot);
        if let Some(s) = snap.as_mut().filter(|s| s.origin == "auto") {
            s.origin = "manual".into();
            let _ = engine::save_snapshot(&st.paths.snapshot, s);
        }
    }
    warnings
}

// ------------------------------------------------------------------ watcher

fn spawn_watcher(app: AppHandle) {
    std::thread::spawn(move || loop {
        // Chi doc ten process (Toolhelp32), khong mo handle toi game
        let procs = platform::enum_processes();
        let (client, game) = engine::game_state(&procs);
        let st = app.state::<AppState>();
        let changed = st.client_running.swap(client, Ordering::SeqCst) != client
            | (st.game_running.swap(game, Ordering::SeqCst) != game);

        let trigger = lk(&st.cfg).trigger;
        let wanted = match trigger {
            Trigger::Manual => None,
            Trigger::OnClient => Some(client || game),
            Trigger::OnMatch => Some(game),
        };
        if !client && !game && st.suppress_auto.swap(false, Ordering::SeqCst) {
            // thoat han LoL -> lan sau lai tu bat
            emit_status(&app);
        }
        if changed {
            emit_status(&app);
        }

        let snap_origin = lk(&st.snapshot).as_ref().map(|s| s.origin.clone());
        if let Some(active) = wanted {
            if active {
                st.missing_polls.store(0, Ordering::SeqCst);
                if snap_origin.is_none() && !st.suppress_auto.load(Ordering::SeqCst) {
                    let _ = do_boost(&app, "auto");
                }
            } else if snap_origin.as_deref() == Some("auto") {
                let n = st.missing_polls.fetch_add(1, Ordering::SeqCst) + 1;
                if n >= RESTORE_AFTER_POLLS {
                    st.missing_polls.store(0, Ordering::SeqCst);
                    let _ = do_restore(&app);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    });
}

// ------------------------------------------------------------------ commands

#[tauri::command]
fn get_status(st: State<AppState>) -> Status {
    status_of(&st)
}

#[tauri::command]
fn get_config(st: State<AppState>) -> AppConfig {
    lk(&st.cfg).clone()
}

#[tauri::command]
async fn save_config(app: AppHandle, cfg: AppConfig) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let old = lk(&st.cfg).clone();
        let mut cfg = cfg;
        cfg.ultimate_plan_guid = old.ultimate_plan_guid.clone();
        let warnings = apply_side_effects(&app, &old, &cfg);
        *lk(&st.cfg) = cfg;
        save_cfg(&st);
        warnings
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn reset_config(app: AppHandle) -> Result<AppConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let old = lk(&st.cfg).clone();
        let d = AppConfig { ultimate_plan_guid: old.ultimate_plan_guid.clone(), ..AppConfig::default() };
        let warnings = apply_side_effects(&app, &old, &d);
        for w in warnings {
            log::warn!("reset: {w}");
        }
        *lk(&st.cfg) = d.clone();
        save_cfg(&st);
        d
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn boost_now(app: AppHandle) -> Result<Report, String> {
    tauri::async_runtime::spawn_blocking(move || do_boost(&app, "manual"))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restore_now(app: AppHandle) -> Result<Report, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        if lk(&st.snapshot).as_ref().map(|s| s.origin == "auto").unwrap_or(false) {
            st.suppress_auto.store(true, Ordering::SeqCst);
        }
        do_restore(&app)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_processes() -> Vec<engine::ProcInfo> {
    tauri::async_runtime::spawn_blocking(engine::list_processes).await.unwrap_or_default()
}

#[tauri::command]
async fn get_stats(app: AppHandle) -> Stats {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let target = lk(&st.cfg).ping_target.clone();
        let (cpu, used, total) = {
            let mut sys = lk(&st.stats_sys);
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            (sys.global_cpu_usage(), sys.used_memory() / 1024 / 1024, sys.total_memory() / 1024 / 1024)
        };
        // Khong chay 2 lan ping chong nhau: neu dang ping thi tra ket qua cu
        let ping_ms = if st.ping_in_flight.swap(true, Ordering::SeqCst) {
            *lk(&st.last_ping)
        } else {
            let p = ping(&target);
            *lk(&st.last_ping) = p;
            st.ping_in_flight.store(false, Ordering::SeqCst);
            p
        };
        Stats {
            cpu_percent: cpu,
            ram_used_mb: used,
            ram_total_mb: total,
            ping_ms,
            client_running: st.client_running.load(Ordering::SeqCst),
            game_running: st.game_running.load(Ordering::SeqCst),
        }
    })
    .await
    .unwrap_or(Stats {
        cpu_percent: 0.0,
        ram_used_mb: 0,
        ram_total_mb: 0,
        ping_ms: None,
        client_running: false,
        game_running: false,
    })
}

#[tauri::command]
fn get_sessions(st: State<AppState>) -> Vec<SessionRecord> {
    load_sessions(&st)
}

#[tauri::command]
fn clear_sessions(st: State<AppState>) {
    let _ = std::fs::remove_file(&st.paths.sessions);
}

#[tauri::command]
fn relaunch_admin(app: AppHandle) -> Result<(), String> {
    platform::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn safe_services() -> Vec<ServiceInfo> {
    engine::SAFE_SERVICES.iter().map(|(name, label)| ServiceInfo { name, label }).collect()
}

/// Tam bo phim tat toan cuc trong luc nguoi dung dang ghi phim moi
#[tauri::command]
fn pause_hotkey(app: AppHandle, st: State<AppState>) {
    st.hotkey_paused.store(true, Ordering::SeqCst);
    let _ = app.global_shortcut().unregister_all();
}

#[tauri::command]
fn resume_hotkey(app: AppHandle, st: State<AppState>) -> Result<(), String> {
    st.hotkey_paused.store(false, Ordering::SeqCst);
    let hk = lk(&st.cfg).hotkey.clone();
    register_hotkey(&app, &hk)
}

#[tauri::command]
fn open_log_dir(app: AppHandle) -> Result<(), String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(&dir);
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ app

/// Thoat an toan: cho thao tac dang chay xong, khoi phuc, roi moi thoat.
fn quit_safely(app: AppHandle) {
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let deadline = Instant::now() + Duration::from_secs(60);
        while st.busy.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
        if lk(&st.snapshot).is_some() {
            if let Err(e) = do_restore(&app) {
                log::error!("Khoi phuc khi thoat that bai: {e}");
            }
        }
        log::info!("Thoat GG Boost");
        app.exit(0);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                    file_name: Some("ggboost".into()),
                }))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout))
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            log::info!("GG Boost {} khoi dong", env!("CARGO_PKG_VERSION"));
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let paths = Paths {
                config: dir.join("config.json"),
                snapshot: dir.join("snapshot.json"),
                sessions: dir.join("sessions.json"),
            };
            let cfg = AppConfig::load(&paths.config);
            let hotkey = cfg.hotkey.clone();
            let minimized = start_minimized && cfg.start_minimized;

            // Phien Boost bi gian doan lan truoc: nap vao state NGAY (truoc watcher)
            // de khong co lan Boost moi nao ghi de trang thai goc.
            let (leftover, snapshot_error) = match engine::load_snapshot(&paths.snapshot) {
                Ok(s) => (s, None),
                Err(e) => (None, Some(e)),
            };
            let game_running_now = {
                let (c, g) = engine::game_state(&platform::enum_processes());
                c || g
            };

            let mut stats_sys = System::new();
            stats_sys.refresh_cpu_usage();

            app.manage(AppState {
                cfg: Mutex::new(cfg),
                snapshot: Mutex::new(leftover.clone()),
                last_report: Mutex::new(None),
                busy: AtomicBool::new(false),
                suppress_auto: AtomicBool::new(false),
                client_running: AtomicBool::new(false),
                game_running: AtomicBool::new(false),
                missing_polls: AtomicU32::new(0),
                hotkey_paused: AtomicBool::new(false),
                ping_in_flight: AtomicBool::new(false),
                last_ping: Mutex::new(None),
                stats_sys: Mutex::new(stats_sys),
                toggle_item: Mutex::new(None),
                paths,
            });
            let handle = app.handle().clone();
            save_cfg(&app.state::<AppState>());

            // Tray
            let toggle_item = MenuItem::with_id(app, "toggle", "Bật Boost", true, None::<&str>)?;
            let show_item = MenuItem::with_id(app, "show", "Mở GG Boost", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Thoát", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&toggle_item, &show_item, &sep, &quit_item])?;
            *lk(&app.state::<AppState>().toggle_item) = Some(toggle_item);

            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("thieu icon"))
                .tooltip("GG Boost")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "toggle" => toggle(app),
                    "show" => show_main(app),
                    "quit" => quit_safely(app.clone()),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            if let Err(e) = register_hotkey(&handle, &hotkey) {
                log::warn!("{e}");
            }

            if let Some(e) = snapshot_error {
                log::error!("{e}");
                notify(&handle, "GG Boost", &format!("{e}. Kiểm tra lại power plan và service nếu máy chạy chậm."));
            }
            if let Some(snap) = leftover {
                if game_running_now {
                    // Dang choi: giu nguyen trang thai Boost, khong mo lai app giua tran
                    log::info!("Tiep tuc phien Boost bi gian doan (game dang chay)");
                    notify(&handle, "GG Boost", "Tiếp tục phiên Boost bị gián đoạn lần trước.");
                } else {
                    log::info!("Khoi phuc phien Boost bi gian doan ({})", snap.started_at);
                    let h = handle.clone();
                    std::thread::spawn(move || {
                        if do_restore(&h).is_ok() {
                            notify(&h, "GG Boost", "Đã khôi phục cài đặt từ phiên Boost bị gián đoạn lần trước");
                        }
                    });
                }
            }

            if !minimized {
                show_main(&handle);
            }
            spawn_watcher(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Nut X chi an xuong tray
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_config,
            save_config,
            reset_config,
            boost_now,
            restore_now,
            list_processes,
            get_stats,
            get_sessions,
            clear_sessions,
            relaunch_admin,
            safe_services,
            pause_hotkey,
            resume_hotkey,
            open_log_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
