//! Lop giao tiep voi he dieu hanh. Ban that nam o `windows.rs`;
//! `stub.rs` chi de code bien dich duoc tren Linux/macOS khi phat trien.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use self::stub::*;

pub type PResult<T> = Result<T, String>;

/// GUID power plan co san cua Windows
pub const PLAN_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const PLAN_ULTIMATE_TEMPLATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

/// Process tho: chi ten + PID, lay ma khong mo handle.
#[derive(Debug, Clone)]
pub struct RawProc {
    pub pid: u32,
    pub name: String,
}

/// Gia tri registry Game DVR truoc khi boost (None = khong ton tai)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameDvrState {
    pub game_dvr_enabled: Option<u32>,
    pub app_capture_enabled: Option<u32>,
}

/// Tim GUID dau tien (8-4-4-4-12 hex) trong chuoi. Khong phu thuoc ngon ngu Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn find_guid(text: &str) -> Option<String> {
    find_all_guids(text).into_iter().next()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn find_all_guids(text: &str) -> Vec<String> {
    let groups = [8usize, 4, 4, 4, 12];
    let total: usize = 36;
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + total <= chars.len() {
        let mut pos = i;
        let mut ok = true;
        for (gi, len) in groups.iter().enumerate() {
            for _ in 0..*len {
                if !chars[pos].is_ascii_hexdigit() {
                    ok = false;
                    break;
                }
                pos += 1;
            }
            if !ok {
                break;
            }
            if gi < groups.len() - 1 {
                if chars[pos] != '-' {
                    ok = false;
                    break;
                }
                pos += 1;
            }
        }
        let boundary_before = i == 0 || !chars[i - 1].is_ascii_hexdigit();
        if ok && boundary_before {
            out.push(chars[i..i + total].iter().collect::<String>().to_lowercase());
            i += total;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_powercfg_output_any_language() {
        let en = "Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)";
        let vi = "GUID Lược đồ Nguồn: 8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C  (Hiệu suất cao)";
        assert_eq!(find_guid(en).unwrap(), "381b4222-f694-41f0-9685-ff5bb260df2e");
        assert_eq!(find_guid(vi).unwrap(), PLAN_HIGH);
        let list = format!("{en}\n{vi} *");
        assert_eq!(find_all_guids(&list).len(), 2);
        assert!(find_guid("no guid here").is_none());
    }
}
