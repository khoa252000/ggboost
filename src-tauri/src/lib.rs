mod config;
mod engine;
mod platform;

use config::{AppConfig, Trigger};
use engine::{Report, SessionRecord, Snapshot};
use serde::Serialize;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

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
    stats_sys: Mutex<System>,
    toggle_item: Mutex<Option<MenuItem<Wry>>>,
    paths: Paths,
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

// ------------------------------------------------------------------ helpers

fn status_of(st: &AppState) -> Status {
    let snapshot = st.snapshot.lock().unwrap().clone();
    Status {
        boosting: snapshot.is_some(),
        busy: st.busy.load(Ordering::SeqCst),
        snapshot,
        last_report: st.last_report.lock().unwrap().clone(),
        elevated: platform::is_elevated(),
        client_running: st.client_running.load(Ordering::SeqCst),
        game_running: st.game_running.load(Ordering::SeqCst),
        is_windows: cfg!(windows),
    }
}

fn emit_status(app: &AppHandle) {
    let st = app.state::<AppState>();
    let s = status_of(&st);
    if let Some(item) = st.toggle_item.lock().unwrap().as_ref() {
        let _ = item.set_text(if s.boosting { "Tắt Boost" } else { "Bật Boost" });
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if s.boosting { "GG Boost — đang Boost" } else { "GG Boost" }));
    }
    let _ = app.emit("status", s);
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let enabled = app.state::<AppState>().cfg.lock().unwrap().notifications;
    if enabled {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

fn save_cfg(st: &AppState) {
    let cfg = st.cfg.lock().unwrap().clone();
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
    if st.snapshot.lock().unwrap().is_some() {
        return Err("Đang Boost rồi".into());
    }
    if st.busy.swap(true, Ordering::SeqCst) {
        return Err("Đang xử lý, chờ chút".into());
    }
    emit_status(app);
    let mut cfg = st.cfg.lock().unwrap().clone();
    let result = match cfg.active().cloned() {
        None => Err("Chưa có profile nào".to_string()),
        Some(profile) => {
            let (snap, report) = engine::boost(&mut cfg, &profile, origin, &st.paths.snapshot);
            // luu lai GUID Ultimate neu vua tao
            {
                let mut live = st.cfg.lock().unwrap();
                live.ultimate_plan_guid = cfg.ultimate_plan_guid.clone();
            }
            save_cfg(&st);
            let msg = format!(
                "Profile {}: đóng {} app, dừng {} service, giải phóng ~{} MB RAM",
                snap.profile_name,
                snap.closed_apps.len(),
                snap.stopped_services.len(),
                snap.ram_freed_mb
            );
            *st.snapshot.lock().unwrap() = Some(snap);
            *st.last_report.lock().unwrap() = Some(report.clone());
            notify(app, "GG Boost đã bật", &msg);
            Ok(report)
        }
    };
    st.busy.store(false, Ordering::SeqCst);
    emit_status(app);
    result
}

fn do_restore(app: &AppHandle) -> Result<Report, String> {
    let st = app.state::<AppState>();
    let snap = match st.snapshot.lock().unwrap().clone() {
        Some(s) => s,
        None => return Err("Chưa Boost".into()),
    };
    if st.busy.swap(true, Ordering::SeqCst) {
        return Err("Đang xử lý, chờ chút".into());
    }
    emit_status(app);
    let relaunch = st.cfg.lock().unwrap().relaunch_apps;
    let report = engine::restore(&snap, relaunch, &st.paths.snapshot);
    push_session(&st, engine::session_from(&snap));
    *st.snapshot.lock().unwrap() = None;
    *st.last_report.lock().unwrap() = Some(report.clone());
    st.busy.store(false, Ordering::SeqCst);
    notify(app, "GG Boost đã tắt", "Máy đã được trả về trạng thái trước khi Boost");
    emit_status(app);
    Ok(report)
}

fn toggle(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let boosting = st.snapshot.lock().unwrap().is_some();
        let r = if boosting {
            let was_auto = st.snapshot.lock().unwrap().as_ref().map(|s| s.origin == "auto").unwrap_or(false);
            if was_auto {
                st.suppress_auto.store(true, Ordering::SeqCst);
            }
            do_restore(&app)
        } else {
            do_boost(&app, "manual")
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

// ------------------------------------------------------------------ watcher

fn spawn_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
        );
        loop {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
            let (client, game) = engine::game_state(&sys);
            let st = app.state::<AppState>();
            let changed = st.client_running.swap(client, Ordering::SeqCst) != client
                || st.game_running.swap(game, Ordering::SeqCst) != game;
            if changed {
                emit_status(&app);
            }

            let trigger = st.cfg.lock().unwrap().trigger;
            let wanted = match trigger {
                Trigger::Manual => None,
                Trigger::OnClient => Some(client || game),
                Trigger::OnMatch => Some(game),
            };
            let snap_origin = st.snapshot.lock().unwrap().as_ref().map(|s| s.origin.clone());
            let busy = st.busy.load(Ordering::SeqCst);

            if let Some(active) = wanted {
                if !active {
                    // het game -> cho phep tu bat lai lan sau
                    if !client && !game {
                        st.suppress_auto.store(false, Ordering::SeqCst);
                    }
                }
                if active {
                    st.missing_polls.store(0, Ordering::SeqCst);
                    if snap_origin.is_none() && !busy && !st.suppress_auto.load(Ordering::SeqCst) {
                        let _ = do_boost(&app, "auto");
                    }
                } else if snap_origin.as_deref() == Some("auto") && !busy {
                    let n = st.missing_polls.fetch_add(1, Ordering::SeqCst) + 1;
                    if n >= RESTORE_AFTER_POLLS {
                        st.missing_polls.store(0, Ordering::SeqCst);
                        let _ = do_restore(&app);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

// ------------------------------------------------------------------ commands

#[tauri::command]
fn get_status(st: State<AppState>) -> Status {
    status_of(&st)
}

#[tauri::command]
fn get_config(st: State<AppState>) -> AppConfig {
    st.cfg.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, st: State<AppState>, cfg: AppConfig) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    let old = st.cfg.lock().unwrap().clone();
    if old.hotkey != cfg.hotkey {
        if let Err(e) = register_hotkey(&app, &cfg.hotkey) {
            warnings.push(e);
            let _ = register_hotkey(&app, &old.hotkey);
        }
    }
    if old.start_with_windows != cfg.start_with_windows {
        if let Err(e) = platform::autostart_set(cfg.start_with_windows) {
            warnings.push(format!("Khởi động cùng Windows: {e}"));
        }
    }
    if old.game_priority_high != cfg.game_priority_high {
        if let Err(e) = platform::ifeo_priority_set(engine::GAME_EXE, cfg.game_priority_high) {
            warnings.push(format!("Ưu tiên CPU cho game: {e}"));
        }
    }
    let mut cfg = cfg;
    cfg.ultimate_plan_guid = old.ultimate_plan_guid.clone();
    *st.cfg.lock().unwrap() = cfg;
    save_cfg(&st);
    Ok(warnings)
}

#[tauri::command]
fn reset_config(st: State<AppState>) -> AppConfig {
    let d = AppConfig {
        ultimate_plan_guid: st.cfg.lock().unwrap().ultimate_plan_guid.clone(),
        ..AppConfig::default()
    };
    *st.cfg.lock().unwrap() = d.clone();
    save_cfg(&st);
    d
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
        if st.snapshot.lock().unwrap().as_ref().map(|s| s.origin == "auto").unwrap_or(false) {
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
        let target = st.cfg.lock().unwrap().ping_target.clone();
        let (cpu, used, total) = {
            let mut sys = st.stats_sys.lock().unwrap();
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            (
                sys.global_cpu_usage(),
                sys.used_memory() / 1024 / 1024,
                sys.total_memory() / 1024 / 1024,
            )
        };
        Stats {
            cpu_percent: cpu,
            ram_used_mb: used,
            ram_total_mb: total,
            ping_ms: ping(&target),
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
fn protected_list() -> Vec<&'static str> {
    engine::PROTECTED.to_vec()
}

// ------------------------------------------------------------------ app

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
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
            let ifeo_wanted = cfg.game_priority_high;
            let leftover = engine::load_snapshot(&paths.snapshot);

            let mut stats_sys = System::new();
            stats_sys.refresh_cpu_usage();

            app.manage(AppState {
                cfg: Mutex::new(cfg),
                snapshot: Mutex::new(None),
                last_report: Mutex::new(None),
                busy: AtomicBool::new(false),
                suppress_auto: AtomicBool::new(false),
                client_running: AtomicBool::new(false),
                game_running: AtomicBool::new(false),
                missing_polls: AtomicU32::new(0),
                stats_sys: Mutex::new(stats_sys),
                toggle_item: Mutex::new(None),
                paths,
            });
            let handle = app.handle().clone();
            save_cfg(&app.state::<AppState>());

            // Uu tien CPU cho game (registry IFEO) - chi can dat mot lan
            if ifeo_wanted && platform::is_elevated() {
                if let Ok(false) = platform::ifeo_priority_get(engine::GAME_EXE) {
                    let _ = platform::ifeo_priority_set(engine::GAME_EXE, true);
                }
            }

            // Tray
            let toggle_item = MenuItem::with_id(app, "toggle", "Bật Boost", true, None::<&str>)?;
            let show_item = MenuItem::with_id(app, "show", "Mở GG Boost", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Thoát", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&toggle_item, &show_item, &sep, &quit_item])?;
            *app.state::<AppState>().toggle_item.lock().unwrap() = Some(toggle_item);

            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("thieu icon"))
                .tooltip("GG Boost")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "toggle" => toggle(app),
                    "show" => show_main(app),
                    "quit" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let _ = do_restore(&app);
                            app.exit(0);
                        });
                    }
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

            // Khoi phuc neu lan truoc bi crash/tat may giua chung
            if let Some(snap) = leftover {
                let h = handle.clone();
                std::thread::spawn(move || {
                    *h.state::<AppState>().snapshot.lock().unwrap() = Some(snap);
                    if do_restore(&h).is_ok() {
                        notify(&h, "GG Boost", "Đã khôi phục cài đặt từ phiên Boost bị gián đoạn lần trước");
                    }
                });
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
            protected_list,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
