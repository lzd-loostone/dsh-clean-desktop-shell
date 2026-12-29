use crate::browser::{self, Browser};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static OPENING: Mutex<()> = Mutex::new(());

fn choose<'a>(
    list: &'a [Browser],
    id: &str,
    default: Option<&'a Browser>,
) -> Result<Option<&'a Browser>, String> {
    if id == "system" {
        return Ok(default);
    }
    list.iter()
        .find(|b| b.id == id)
        .map(Some)
        .ok_or_else(|| "找不到已选择的浏览器，请在悬浮球设置 → 启动浏览器中重新选择。".into())
}

fn same_program(expected: &Path, actual: &Path) -> bool {
    let normalize = |p: &Path| p.to_string_lossy().replace(char::from(92), "/");
    normalize(expected).eq_ignore_ascii_case(&normalize(actual))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    App,
    Registered,
    Tab,
}

fn mode_for(id: &str, app_window: bool) -> Mode {
    match (id, app_window) {
        (_, false) => Mode::Tab,
        ("ego", true) => Mode::Registered,
        _ => Mode::App,
    }
}

fn browser_args(url: &str, mode: Mode, profile: Option<&str>) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(profile) = profile {
        args.push(format!("--profile-directory={profile}"));
    }
    args.push(if mode == Mode::App {
        format!("--app={url}")
    } else {
        url.to_owned()
    });
    args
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
        "ego lite",
        "ego (lite)",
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
    name.contains("deepseek harness") && name.ends_with(".ico")
}

// Chromium manifest ID for http://127.0.0.1:3080/. An app-id launch cannot carry a login URL.
const LOCAL_APP_ID: &str = "hgiemfgfjhalibdoboikeiepnnjapnpc";
fn use_registered_app(url: &str) -> bool {
    url.trim_end_matches('/') == "http://127.0.0.1:3080"
}

fn registered_args(profile: &str, url: &str) -> Vec<String> {
    let mut args = launch_args(LOCAL_APP_ID, profile).to_vec();
    // ego can create the registered window without navigating to the manifest start URL.
    let destination = if use_registered_app(url) {
        "http://127.0.0.1:3080/"
    } else {
        url
    };
    args.push(format!(
        "--app-launch-url-for-shortcuts-menu-item={destination}"
    ));
    args
}

fn find_app(browser: &Browser) -> Option<(String, String)> {
    // ego can import Chrome icons without registering the corresponding web app.
    if browser.id == "ego" {
        return None;
    }
    let root = &browser.user_data;
    let mut profiles = std::fs::read_dir(root).ok()?.flatten().collect::<Vec<_>>();
    profiles.sort_by_key(|p| p.file_name());
    for profile in profiles {
        let app = profile
            .path()
            .join("Web Applications")
            .join(format!("_crx_{LOCAL_APP_ID}"));
        let Ok(files) = std::fs::read_dir(app) else {
            continue;
        };
        if files
            .flatten()
            .any(|f| is_app_icon(&f.file_name().to_string_lossy()))
        {
            return Some((
                LOCAL_APP_ID.into(),
                profile.file_name().to_string_lossy().into_owned(),
            ));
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
        let rows = &mut *(param.0 as *mut Vec<(HWND, bool)>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut title = [0u16; 512];
        let mut class = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title) as usize;
        let class_len = GetClassNameW(hwnd, &mut class) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let title = String::from_utf16_lossy(&title[..title_len]);
        let class = String::from_utf16_lossy(&class[..class_len]);
        if class != "Chrome_WidgetWin_1"
            || pid == std::process::id()
            || !title.contains("DeepSeek Harness")
        {
            return BOOL(1);
        }
        let app = is_pwa_window(&class, &title, pid, std::process::id());
        rows.push((hwnd, app));
        BOOL(1)
    }
    fn belongs_to(hwnd: HWND, exe: &Path) -> bool {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return false;
            }
            let mut buffer = [0u16; 32768];
            let mut len = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
            CloseHandle(process);
            ok != 0
                && same_program(
                    exe,
                    Path::new(&OsString::from_wide(&buffer[..len as usize])),
                )
        }
    }

    pub(super) fn foreground(exe: &Path) -> bool {
        let hwnd = unsafe { GetForegroundWindow() };
        !hwnd.0.is_null() && belongs_to(hwnd, exe)
    }

    fn find_window(exe: &Path, mode: Mode, identity: Option<&str>) -> Result<Option<HWND>, String> {
        let mut rows: Vec<(HWND, bool)> = Vec::new();
        unsafe { EnumWindows(Some(collect), LPARAM(&mut rows as *mut _ as isize)) }
            .map_err(|e| format!("无法枚举窗口: {e}"))?;
        Ok(rows
            .into_iter()
            .find(|(hwnd, app)| {
                belongs_to(*hwnd, exe)
                    && match mode {
                        Mode::Registered => identity.is_some_and(|id| {
                            crate::shortcut::window_app_id(*hwnd).as_deref() == Some(id)
                        }),
                        Mode::App => *app,
                        Mode::Tab => !app,
                    }
            })
            .map(|(hwnd, _)| hwnd))
    }
    fn focus(hwnd: HWND, minimize_retry: bool) -> Result<(), String> {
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
            if minimize_retry {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            std::thread::sleep(Duration::from_millis(120));
            if GetForegroundWindow() == hwnd {
                Ok(())
            } else {
                Err("无法聚焦现有 DSH 窗口".into())
            }
        }
    }

    fn spawn(exe: &Path, args: &[String]) -> std::io::Result<()> {
        std::process::Command::new(exe)
            .args(args)
            .creation_flags(0x08000000 | 0x00000008)
            .spawn()
            .map(|_| ())
    }

    pub(super) fn open(url: &str, browser: &Browser, app_window: bool) -> Result<(), String> {
        let mode = mode_for(browser.id, app_window);
        let local = reqwest::Url::parse(url).is_ok_and(|u| {
            u.origin().ascii_serialization() == "http://127.0.0.1:3080" && u.path() == "/"
        });
        let registration = if mode == Mode::Registered {
            if !local {
                return Err(
                    "ego 的 DSH 应用仅对应本机 127.0.0.1:3080，其他地址请关闭独立窗口。".into(),
                );
            }
            Some(crate::shortcut::registered_app(&browser.proxy, LOCAL_APP_ID).ok_or(
                "请先用 ego lite 打开 http://127.0.0.1:3080 并安装 DeepSeek Harness 应用，保留开始菜单快捷方式。",
            )?)
        } else {
            None
        };
        let identity = registration.as_ref().map(|app| app.identity.as_str());
        if !local {
            return spawn(&browser.exe, &browser_args(url, mode, None))
                .map_err(|e| format!("无法启动 {}：{e}", browser.label));
        }
        if let Some(hwnd) = find_window(&browser.exe, mode, identity)? {
            return focus(hwnd, mode != Mode::Registered);
        }
        if let Some(app) = &registration {
            spawn(&browser.proxy, &registered_args(&app.profile, url))
                .map_err(|e| format!("无法启动 ego 的 DSH 应用：{e}"))?;
        } else {
            let app = find_app(browser);
            let mut launched = false;
            if mode == Mode::App && use_registered_app(url) && browser.proxy.is_file() {
                if let Some((id, profile)) = &app {
                    match spawn(&browser.proxy, &launch_args(id, profile)) {
                        Ok(()) => launched = true,
                        Err(e) => {
                            crate::report(format!("PWA 启动失败，改用同一浏览器的独立窗口：{e}"))
                        }
                    }
                }
            }
            if !launched {
                let profile = app.as_ref().map(|(_, p)| p.as_str());
                spawn(&browser.exe, &browser_args(url, mode, profile))
                    .map_err(|e| format!("无法启动 {}：{e}", browser.label))?;
            }
        }
        // A successful spawn can hand off to an existing browser. Never launch twice on timeout.
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(hwnd) = find_window(&browser.exe, mode, identity)? {
                return focus(hwnd, mode != Mode::Registered);
            }
            if Instant::now() >= deadline {
                if browser.id != "ego" && foreground(&browser.exe) {
                    return Ok(());
                }
                return Err(format!("等待 {} 的 DSH 窗口超时", browser.label));
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    }
}

pub fn foreground(exe: &Path) -> bool {
    win::foreground(exe)
}

pub fn open(url: &str, cfg: &serde_json::Value) -> Result<Option<PathBuf>, String> {
    let _guard = OPENING.lock().map_err(|_| "浏览器启动锁已损坏")?;
    let list = browser::installed();
    let id = cfg["browser"].as_str().unwrap_or("system");
    let Some(target) = choose(&list, id, browser::system_default(&list))? else {
        ::open::that(url).map_err(|e| e.to_string())?;
        return Ok(None);
    };
    win::open(url, target, cfg["appWindow"] != false)?;
    Ok(Some(target.exe.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_target_requires_its_foreground_process() {
        let exe = Path::new("C:/Program Files/Citro Labs/ego lite/Application/ego.exe");
        assert!(same_program(
            exe,
            Path::new("c:/program files/citro labs/ego lite/application/EGO.EXE")
        ));
        assert!(!same_program(exe, Path::new("C:/unrelated/ego.exe")));
        assert!(!same_program(
            exe,
            Path::new("C:/Google/Chrome/Application/chrome.exe")
        ));
    }
    fn browser_fixture(id: &'static str) -> Browser {
        Browser {
            id,
            label: id,
            exe: PathBuf::from(format!("{id}.exe")),
            proxy: PathBuf::new(),
            user_data: PathBuf::new(),
        }
    }
    #[test]
    fn launch_choice_is_strict_and_system_default_is_respected() {
        let list = vec![browser_fixture("chrome"), browser_fixture("ego")];
        assert_eq!(
            choose(&list, "ego", Some(&list[0])).unwrap().unwrap().id,
            "ego"
        );
        assert!(choose(&list, "edge", Some(&list[0])).is_err());
        assert_eq!(
            choose(&list, "system", Some(&list[0])).unwrap().unwrap().id,
            "chrome"
        );
        assert_eq!(
            choose(&list, "system", Some(&list[1])).unwrap().unwrap().id,
            "ego"
        );
        assert!(choose(&list, "system", None).unwrap().is_none());
    }
    #[test]
    fn pwa_only_handles_its_registered_root_and_never_discards_login_links() {
        assert!(use_registered_app("http://127.0.0.1:3080/"));
        assert!(!use_registered_app("http://127.0.0.1:3080/?token=fixture"));
        assert!(!use_registered_app("http://127.0.0.1:8000/"));
        assert!(!use_registered_app("https://example.org/"));
    }
    #[test]
    fn imported_icon_does_not_select_a_pwa_or_profile_in_ego() {
        let root = std::env::temp_dir().join(format!("pwa-{}", std::process::id()));
        for (profile, id) in [("Default", "another-instance"), ("Profile 2", LOCAL_APP_ID)] {
            let path = root
                .join(profile)
                .join("Web Applications")
                .join(format!("_crx_{id}"));
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("DeepSeek Harness.ico"), []).unwrap();
        }
        let mut chrome = browser_fixture("chrome");
        chrome.user_data = root.clone();
        let mut ego = browser_fixture("ego");
        ego.user_data = root.clone();
        let imported = find_app(&ego);
        let registered = find_app(&chrome);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(imported, None);
        assert_eq!(registered, Some((LOCAL_APP_ID.into(), "Profile 2".into())));
    }
    #[test]
    fn installed_app_requires_specific_harness_icon() {
        assert!(!is_app_icon("DeepSeek Chat.ico"));
        assert!(!is_app_icon("DeepSeek.ico"));
        assert!(is_app_icon("DeepSeek Harness.ico"));
    }
    #[test]
    fn app_fallback_and_plain_tab_are_distinct() {
        let url = "http://127.0.0.1:3080/?token=a&b=c";
        assert_eq!(browser_args(url, Mode::App, None), [format!("--app={url}")]);
        assert_eq!(browser_args(url, Mode::Tab, None), [url]);
        assert_eq!(
            browser_args(url, Mode::Tab, Some("Profile 2")),
            ["--profile-directory=Profile 2", url]
        );
    }

    #[test]
    fn ego_requires_the_registered_app_in_standalone_mode() {
        assert_eq!(mode_for("ego", true), Mode::Registered);
        for root in ["http://127.0.0.1:3080", "http://127.0.0.1:3080/"] {
            assert_eq!(
                registered_args("Profile 2", root),
                [
                    "--profile-directory=Profile 2".to_owned(),
                    format!("--app-id={LOCAL_APP_ID}"),
                    "--app-launch-url-for-shortcuts-menu-item=http://127.0.0.1:3080/".to_owned(),
                ]
            );
        }
        let login = "http://127.0.0.1:3080/?token=fixture";
        assert_eq!(
            registered_args("Profile 2", login)[2],
            format!("--app-launch-url-for-shortcuts-menu-item={login}")
        );
        assert_eq!(mode_for("ego", false), Mode::Tab);
        for id in ["chrome", "edge", "brave", "vivaldi"] {
            assert_eq!(mode_for(id, true), Mode::App);
            assert_eq!(mode_for(id, false), Mode::Tab);
        }
    }
    #[test]
    #[ignore = "opens the installed ego DSH app on an interactive Windows desktop"]
    fn live_ego_pwa_opens_and_reuses_the_registered_window() {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let browsers = browser::installed();
        let ego = browsers.iter().find(|b| b.id == "ego").unwrap();
        let app = crate::shortcut::registered_app(&ego.proxy, LOCAL_APP_ID).unwrap();
        let cfg = serde_json::json!({"browser":"ego", "appWindow":true});
        let mut previous = None;
        for _ in 0..2 {
            let start = std::time::Instant::now();
            let target = open("http://127.0.0.1:3080/", &cfg).unwrap().unwrap();
            let hwnd = unsafe { GetForegroundWindow() };
            assert!(foreground(&target));
            assert_eq!(
                crate::shortcut::window_app_id(hwnd).as_deref(),
                Some(app.identity.as_str())
            );
            println!("ego PWA: {hwnd:?} {:?}", start.elapsed());
            if let Some(old) = previous {
                assert_eq!(old, hwnd);
            }
            previous = Some(hwnd);
        }
    }

    #[test]
    fn matches_app_windows_but_not_browser_tabs_or_own_process() {
        assert!(!is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness - ego",
            42,
            7
        ));
        assert!(is_pwa_window(
            "Chrome_WidgetWin_1",
            "DeepSeek Harness",
            42,
            7
        ));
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
}
