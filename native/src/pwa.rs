use std::path::{Path, PathBuf};
use std::sync::Mutex;

static OPENING: Mutex<()> = Mutex::new(());
const USER_CHOICE_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice";

fn fallback_allowed(launched: bool, found_window: bool) -> bool {
    !launched && !found_window
}

fn is_pwa_window(class: &str, title: &str, pid: u32, self_pid: u32) -> bool {
    if class != "Chrome_WidgetWin_1" || pid == self_pid || !title.contains("DeepSeek Harness") {
        return false;
    }
    let lower = title.to_lowercase();
    let without_number = match lower.rsplit_once(' ') {
        Some((prefix, number))
            if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            prefix
        }
        _ => &lower,
    };
    ![
        "google chrome",
        "microsoft edge",
        "brave",
        "vivaldi",
        "opera",
        "ego",
        "mozilla firefox",
    ]
    .iter()
    .any(|browser| without_number.ends_with(&format!(" - {browser}")))
}

fn launch_args(app_id: &str, profile: &str) -> [String; 2] {
    [
        format!("--profile-directory={profile}"),
        format!("--app-id={app_id}"),
    ]
}

fn is_app_icon(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("deepseek") && name.ends_with(".ico")
}

struct Browser {
    prog_id: &'static str,
    proxy: PathBuf,
    user_data: PathBuf,
}

fn browsers() -> Vec<Browser> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let pf = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let pf86 = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default());
    [
        (
            "ChromeHTML",
            pf.join("Google/Chrome/Application/chrome_proxy.exe"),
            local.join("Google/Chrome/User Data"),
        ),
        (
            "MSEdgeHTM",
            pf86.join("Microsoft/Edge/Application/msedge_proxy.exe"),
            local.join("Microsoft/Edge/User Data"),
        ),
        (
            "BraveHTML",
            pf.join("BraveSoftware/Brave-Browser/Application/brave_proxy.exe"),
            local.join("BraveSoftware/Brave-Browser/User Data"),
        ),
        (
            "VivaldiHTM",
            local.join("Vivaldi/Application/vivaldi_proxy.exe"),
            local.join("Vivaldi/User Data"),
        ),
        (
            "",
            pf.join("Citro Labs/ego lite/Application/chrome_proxy.exe"),
            local.join("Citro Labs/ego lite/User Data"),
        ),
    ]
    .into_iter()
    .map(|(prog_id, proxy, user_data)| Browser {
        prog_id,
        proxy,
        user_data,
    })
    .collect()
}

fn find_app(root: &Path) -> Option<(String, String)> {
    for profile in std::fs::read_dir(root).ok()?.flatten() {
        if !profile
            .file_type()
            .ok()
            .map(|t| t.is_dir())
            .unwrap_or(false)
        {
            continue;
        }
        let Ok(apps) = std::fs::read_dir(profile.path().join("Web Applications")) else {
            continue;
        };
        for app in apps.flatten() {
            let name = app.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_prefix("_crx_") else {
                continue;
            };
            if !app.file_type().ok().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(files) = std::fs::read_dir(app.path()) else {
                continue;
            };
            if files
                .flatten()
                .any(|f| is_app_icon(&f.file_name().to_string_lossy()))
            {
                return Some((
                    id.to_string(),
                    profile.file_name().to_string_lossy().into_owned(),
                ));
            }
        }
    }
    None
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, Instant};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
        SW_MINIMIZE, SW_RESTORE,
    };

    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        let rows = &mut *(param.0 as *mut Vec<HWND>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut title = [0u16; 512];
        let mut class = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title) as usize;
        let class_len = GetClassNameW(hwnd, &mut class) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if is_pwa_window(
            &String::from_utf16_lossy(&class[..class_len]),
            &String::from_utf16_lossy(&title[..title_len]),
            pid,
            std::process::id(),
        ) {
            rows.push(hwnd);
        }
        BOOL(1)
    }

    fn windows() -> Result<Vec<HWND>, String> {
        let mut rows = Vec::new();
        unsafe { EnumWindows(Some(collect), LPARAM(&mut rows as *mut _ as isize)) }
            .map_err(|e| format!("无法枚举窗口: {e}"))?;
        Ok(rows)
    }

    fn focus(hwnd: HWND) -> Result<(), String> {
        unsafe {
            let mut rect = RECT::default();
            let parked = GetWindowRect(hwnd, &mut rect).is_ok() && rect.left <= -10000;
            if IsIconic(hwnd).as_bool() || parked {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            std::thread::sleep(Duration::from_millis(60));
            if GetForegroundWindow() == hwnd {
                return Ok(());
            }
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            std::thread::sleep(Duration::from_millis(120));
            if GetForegroundWindow() == hwnd {
                Ok(())
            } else {
                Err("无法聚焦现有 PWA 窗口".into())
            }
        }
    }

    fn default_prog_id() -> Option<String> {
        let out = std::process::Command::new("reg")
            .args(["query", USER_CHOICE_KEY])
            .creation_flags(0x08000000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .find_map(|line| {
                let fields: Vec<_> = line.split_whitespace().collect();
                if fields.len() >= 3
                    && fields[0].eq_ignore_ascii_case("ProgId")
                    && fields[1].eq_ignore_ascii_case("REG_SZ")
                {
                    Some(fields[2].to_string())
                } else {
                    None
                }
            })
    }

    fn fallback(url: &str, launched: bool, found_window: bool, reason: &str) -> Result<(), String> {
        crate::report(reason.to_string());
        if fallback_allowed(launched, found_window) {
            ::open::that(url).map_err(|e| e.to_string())
        } else {
            Err(reason.to_string())
        }
    }

    fn focus_existing(hwnd: HWND) -> Result<(), String> {
        focus(hwnd).map_err(|err| {
            crate::report(err.clone());
            err
        })
    }

    pub(super) fn open(url: &str) -> Result<(), String> {
        let before = match windows() {
            Ok(rows) => rows,
            Err(err) => {
                return fallback(url, false, false, &err);
            }
        };
        if let Some(&hwnd) = before.first() {
            return focus_existing(hwnd);
        }
        let default = default_prog_id();
        let mut candidates: Vec<_> = browsers()
            .into_iter()
            .filter(|b| b.proxy.is_file())
            .filter_map(|b| find_app(&b.user_data).map(|app| (b, app)))
            .collect();
        if let Some(ref id) = default {
            if let Some(pos) = candidates.iter().position(|(b, _)| b.prog_id == id) {
                candidates.swap(0, pos);
            }
        }
        let Some((browser, (id, profile))) = candidates.first() else {
            match windows() {
                Ok(rows) if !rows.is_empty() => return focus_existing(rows[0]),
                Err(err) => return fallback(url, false, false, &err),
                _ => return ::open::that(url).map_err(|e| e.to_string()),
            }
        };
        match windows() {
            Ok(rows) if !rows.is_empty() => return focus_existing(rows[0]),
            Err(err) => return fallback(url, false, false, &err),
            _ => {}
        }
        if let Err(err) = std::process::Command::new(&browser.proxy)
            .args(launch_args(id, profile))
            .creation_flags(0x08000000 | 0x00000008)
            .spawn()
        {
            crate::report(format!("无法启动 PWA: {err}"));
            match windows() {
                Ok(rows) if !rows.is_empty() => return focus_existing(rows[0]),
                Err(err) => return fallback(url, false, false, &err),
                _ => return ::open::that(url).map_err(|e| e.to_string()),
            }
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let rows = match windows() {
                Ok(rows) => rows,
                Err(err) => return fallback(url, true, false, &err),
            };
            if let Some(hwnd) = rows.into_iter().find(|hwnd| !before.contains(hwnd)) {
                return focus_existing(hwnd);
            }
            if Instant::now() >= deadline {
                return fallback(url, true, false, "等待 PWA 窗口超时");
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    }
}

pub fn open(url: &str) -> Result<(), String> {
    let _guard = match OPENING.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return Ok(()),
        Err(std::sync::TryLockError::Poisoned(_)) => return Err("PWA 启动锁已损坏".into()),
    };
    #[cfg(windows)]
    {
        win::open(url)
    }
    #[cfg(not(windows))]
    {
        ::open::that(url).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_app_windows_but_not_browser_tabs_or_own_process() {
        assert!(is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness - session",
            42,
            7
        ));
        assert!(!is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness - Google Chrome 2",
            42,
            7
        ));
        assert!(!is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness - microsoft edge",
            42,
            7
        ));
        assert!(!is_pwa_window("Other", "DeepSeek Harness", 42, 7));
        assert!(!is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness",
            7,
            7
        ));
    }

    #[test]
    fn builds_installed_app_arguments() {
        assert_eq!(
            launch_args("abc", "Profile 1"),
            ["--profile-directory=Profile 1", "--app-id=abc"]
        );
    }

    #[test]
    fn recognizes_only_deepseek_icon_names() {
        assert!(is_app_icon("DeepSeek Harness.ICO"));
        assert!(!is_app_icon("DeepSeek.png"));
        assert!(!is_app_icon("other.ico"));
    }

    #[test]
    fn default_browser_registry_path_has_separators() {
        assert_eq!(USER_CHOICE_KEY.split('\\').count(), 9);
        assert!(USER_CHOICE_KEY.ends_with(r"http\UserChoice"));
    }

    #[test]
    fn fallback_never_follows_launch_or_detected_window() {
        assert!(fallback_allowed(false, false));
        assert!(!fallback_allowed(true, false));
        assert!(!fallback_allowed(false, true));
        assert!(!fallback_allowed(true, true));
    }
}
