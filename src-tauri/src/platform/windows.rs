//! Cai dat that tren Windows. Nguyen tac:
//! - KHONG mo handle toi process game / Riot / Vanguard.
//! - Moi thay doi deu ghi lai gia tri cu de khoi phuc.
//! - Lenh he thong chay an cua so (CREATE_NO_WINDOW).

use super::{find_all_guids, find_guid, GameDvrState, PResult, RawProc};
use std::ffi::{c_void, OsStr};
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_service::service::{ServiceAccess, ServiceState};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_NOT_ALL_ASSIGNED, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LUID,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run(cmd: &str, args: &[&str]) -> PResult<String> {
    let out = Command::new(cmd)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{cmd}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!("{cmd} {}: {}{}", args.join(" "), stdout.trim(), stderr.trim()))
    }
}

// ---------------------------------------------------------------- quyen admin

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn relaunch_as_admin() -> PResult<()> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().replace('\'', "''");
    run(
        "powershell",
        &[
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &format!("Start-Process -FilePath '{exe}' -Verb RunAs"),
        ],
    )
    .map(|_| ())
}

fn enable_privilege(name: &str) -> PResult<()> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err("OpenProcessToken that bai".into());
        }
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        if LookupPrivilegeValueW(std::ptr::null(), wide.as_ptr(), &mut luid) == 0 {
            CloseHandle(token);
            return Err(format!("Khong tim thay privilege {name}"));
        }
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        let ok = AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        // AdjustTokenPrivileges tra ve thanh cong ca khi khong cap duoc -> phai xem GetLastError
        let last = GetLastError();
        CloseHandle(token);
        if ok == 0 || last == ERROR_NOT_ALL_ASSIGNED {
            return Err(format!("Không bật được quyền {name} (cần chạy GG Boost với quyền Admin)"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- liet ke process
// Dung Toolhelp32: chi doc ten + PID tu snapshot cua kernel, KHONG mo handle toi process nao.
// Nho vay watcher co the theo doi game ma khong bao gio cham vao League of Legends.exe / Vanguard.

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn enum_processes() -> Vec<RawProc> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                out.push(RawProc { pid: e.th32ProcessID, name: wide_to_string(&e.szExeFile) });
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

fn session_of(pid: u32) -> Option<u32> {
    let mut sid: u32 = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut sid) } != 0 {
        Some(sid)
    } else {
        None
    }
}

/// Process co thuoc phien dang nhap hien tai khong (khong dong app cua user khac).
pub fn in_current_session(pid: u32) -> bool {
    match (session_of(pid), session_of(unsafe { GetCurrentProcessId() })) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Handle toi MOT process can dong. Chi mo sau khi da loc ten + danh sach bao ve.
/// Quyen toi thieu: doc duong dan exe, cho, va tat. Khong co quyen doc bo nho.
pub struct ProcHandle {
    h: HANDLE,
    pub pid: u32,
}

unsafe impl Send for ProcHandle {}

impl Drop for ProcHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.h);
        }
    }
}

impl ProcHandle {
    pub fn open(pid: u32, terminate: bool) -> Option<Self> {
        let mut access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        if terminate {
            access |= PROCESS_TERMINATE;
        }
        let h = unsafe { OpenProcess(access, 0, pid) };
        if h.is_null() {
            None
        } else {
            Some(Self { h, pid })
        }
    }

    pub fn exe_path(&self) -> Option<String> {
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size) };
        if ok != 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }

    pub fn memory_mb(&self) -> u64 {
        let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if unsafe { K32GetProcessMemoryInfo(self.h, &mut c, c.cb) } != 0 {
            (c.WorkingSetSize / 1024 / 1024) as u64
        } else {
            0
        }
    }

    /// Van con chay? Dung handle da giu nen khong bi nham khi PID bi tai su dung.
    pub fn is_alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.h, 0) == WAIT_TIMEOUT }
    }

    pub fn terminate(&self) -> bool {
        unsafe { TerminateProcess(self.h, 1) != 0 }
    }
}

// ---------------------------------------------------------------- cua so

struct EnumCtx<'a> {
    pids: &'a [u32],
    sent: usize,
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut EnumCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if ctx.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        ctx.sent += 1;
    }
    1
}

/// Gui WM_CLOSE (giong bam nut X) toi moi cua so hien cua cac pid.
/// App co the hoi "Luu thay doi?" - khi do se bi kill sau timeout,
/// nen profile nen tranh app soan thao neu nguoi dung hay de do.
pub fn post_close_to_windows(pids: &[u32]) -> usize {
    let mut ctx = EnumCtx { pids, sent: 0 };
    unsafe {
        EnumWindows(Some(enum_cb), &mut ctx as *mut EnumCtx as *mut c_void as LPARAM);
    }
    ctx.sent
}

/// Mo app voi quyen thuong (khong ke thua quyen Admin cua GG Boost)
/// bang cach nho explorer.exe khoi chay.
pub fn launch_unelevated(exe: &str) -> PResult<()> {
    Command::new("explorer.exe")
        .arg(exe)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Khong mo lai duoc {exe}: {e}"))
}

// ---------------------------------------------------------------- power plan

pub fn power_get_active() -> PResult<String> {
    let out = run("powercfg", &["/getactivescheme"])?;
    find_guid(&out).ok_or_else(|| "Khong doc duoc power plan hien tai".into())
}

pub fn power_set_active(guid: &str) -> PResult<()> {
    run("powercfg", &["/setactive", guid]).map(|_| ())
}

pub fn power_list() -> PResult<Vec<String>> {
    Ok(find_all_guids(&run("powercfg", &["/list"])?))
}

pub fn power_duplicate(template: &str) -> PResult<String> {
    let out = run("powercfg", &["-duplicatescheme", template])?;
    // Output chua GUID template + GUID moi; lay GUID khac template
    find_all_guids(&out)
        .into_iter()
        .find(|g| g != template)
        .ok_or_else(|| "Khong tao duoc Ultimate Performance".into())
}

// ---------------------------------------------------------------- services

fn open_service(name: &str, access: ServiceAccess) -> PResult<windows_service::service::Service> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|e| format!("SCM: {e}"))?;
    mgr.open_service(name, access).map_err(|e| format!("{name}: {e}"))
}

pub fn service_is_running(name: &str) -> PResult<bool> {
    let svc = open_service(name, ServiceAccess::QUERY_STATUS)?;
    let st = svc.query_status().map_err(|e| format!("{name}: {e}"))?;
    Ok(st.current_state == ServiceState::Running)
}

fn wait_state(svc: &windows_service::service::Service, leave: ServiceState, secs: u64) -> Option<ServiceState> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    loop {
        let st = svc.query_status().ok()?.current_state;
        if st != leave || std::time::Instant::now() >= deadline {
            return Some(st);
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Dung service va CHO toi khi Stopped (toi da 10s).
pub fn service_stop(name: &str) -> PResult<()> {
    let svc = open_service(name, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)?;
    svc.stop().map_err(|e| format!("Dừng {name}: {e}"))?;
    match wait_state(&svc, ServiceState::StopPending, 10) {
        Some(ServiceState::Stopped) => Ok(()),
        Some(s) => Err(format!("{name} chưa dừng hẳn sau 10 giây ({s:?})")),
        None => Err(format!("Không đọc được trạng thái {name}")),
    }
}

pub fn service_start(name: &str) -> PResult<()> {
    let svc = open_service(name, ServiceAccess::START | ServiceAccess::QUERY_STATUS)?;
    // Neu dang StopPending thi cho dung xong moi bat lai
    match wait_state(&svc, ServiceState::StopPending, 10) {
        Some(ServiceState::Running) | Some(ServiceState::StartPending) => return Ok(()),
        _ => {}
    }
    svc.start(&[] as &[&OsStr]).map_err(|e| format!("Bật lại {name}: {e}"))
}

// ---------------------------------------------------------------- Game DVR

const DVR_KEY: &str = r"System\GameConfigStore";
const DVR_VAL: &str = "GameDVR_Enabled";
const CAPTURE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
const CAPTURE_VAL: &str = "AppCaptureEnabled";

fn hkcu_get(path: &str, val: &str) -> Option<u32> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(path)
        .ok()
        .and_then(|k| k.get_value::<u32, _>(val).ok())
}

fn hkcu_set(path: &str, val: &str, v: Option<u32>) -> PResult<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(path)
        .map_err(|e| format!("{path}: {e}"))?;
    match v {
        Some(x) => key.set_value(val, &x).map_err(|e| e.to_string()),
        None => {
            let _ = key.delete_value(val);
            Ok(())
        }
    }
}

pub fn game_dvr_get() -> PResult<GameDvrState> {
    Ok(GameDvrState {
        game_dvr_enabled: hkcu_get(DVR_KEY, DVR_VAL),
        app_capture_enabled: hkcu_get(CAPTURE_KEY, CAPTURE_VAL),
    })
}

pub fn game_dvr_disable() -> PResult<()> {
    hkcu_set(DVR_KEY, DVR_VAL, Some(0))?;
    hkcu_set(CAPTURE_KEY, CAPTURE_VAL, Some(0))
}

pub fn game_dvr_restore(s: &GameDvrState) -> PResult<()> {
    hkcu_set(DVR_KEY, DVR_VAL, s.game_dvr_enabled)?;
    hkcu_set(CAPTURE_KEY, CAPTURE_VAL, s.app_capture_enabled)
}

// ---------------------------------------------------------------- CPU priority qua IFEO
// Windows tu ap dung khi game khoi dong -> GG Boost khong can cham vao process game.

fn ifeo_path(exe: &str) -> String {
    format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions")
}

pub fn ifeo_priority_set(exe: &str, enabled: bool) -> PResult<()> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = ifeo_path(exe);
    if enabled {
        let (key, _) = hklm.create_subkey(&path).map_err(|e| format!("IFEO: {e} (can Admin)"))?;
        // 6 = AboveNormal: du uu tien ma khong gianh CPU cua audio/Discord/input nhu High (3)
        key.set_value("CpuPriorityClass", &6u32).map_err(|e| e.to_string())
    } else {
        match hklm.delete_subkey_all(&path) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("IFEO: {e}")),
        }
    }
}

// ---------------------------------------------------------------- RAM standby

#[link(name = "ntdll")]
extern "system" {
    fn NtSetSystemInformation(class: i32, info: *mut c_void, len: u32) -> i32;
}

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const MEMORY_PURGE_STANDBY_LIST: i32 = 4;

pub fn purge_standby_memory() -> PResult<()> {
    enable_privilege("SeProfileSingleProcessPrivilege")?;
    let mut cmd = MEMORY_PURGE_STANDBY_LIST;
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            &mut cmd as *mut i32 as *mut c_void,
            std::mem::size_of::<i32>() as u32,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("Don RAM that bai (NTSTATUS 0x{:08X})", status as u32))
    }
}

// ---------------------------------------------------------------- mang

pub fn flush_dns() -> PResult<()> {
    run("ipconfig", &["/flushdns"]).map(|_| ())
}

// ---------------------------------------------------------------- khoi dong cung Windows
// Dung Task Scheduler (RunLevel Highest) de khong hien UAC moi lan dang nhap.

const TASK_NAME: &str = "GGBoost";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn autostart_set(enabled: bool) -> PResult<()> {
    if !enabled {
        return match run("schtasks", &["/Delete", "/TN", TASK_NAME, "/F"]) {
            Ok(_) => Ok(()),
            Err(_) => Ok(()), // chua co task thi thoi
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT10S</Delay></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{cmd}</Command><Arguments>--minimized</Arguments></Exec>
  </Actions>
</Task>"#,
        user = xml_escape(&user),
        cmd = xml_escape(&exe.to_string_lossy()),
    );
    // schtasks doc tot nhat voi UTF-16 LE co BOM
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    // Ten file ngau nhien + create_new: tranh bi tien trinh khac trao file truoc khi schtasks doc
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("ggboost_task_{}_{nonce}.xml", std::process::id()));
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let res = run("schtasks", &["/Create", "/TN", TASK_NAME, "/XML", &tmp.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(&tmp);
    res.map(|_| ())
}
