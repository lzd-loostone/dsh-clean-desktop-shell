#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod bridge;
mod browser;
mod config;
mod display;
mod launcher;
mod layout;
mod overlay;
mod pwa;
mod shortcut;
mod tray;
mod update;

use serde_json::{json, Value};
use std::{
    sync::mpsc::{self, Sender},
    thread,
};
mod ball;
mod bubble;
mod canvas;
mod card;
mod editor;
mod form;
mod panels;
mod ui;
#[derive(Clone)]
struct AppHandle {
    tx: Sender<Event>,
    owner: usize,
}
struct Event {
    source: String,
    action: String,
    value: Value,
}
fn post(app: &AppHandle, source: &str, action: &str, value: Value) {
    let _ = app.tx.send(Event {
        source: source.into(),
        action: action.into(),
        value,
    });
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(app.owner as _, 0, 0, 0);
    }
}
fn send(app: &AppHandle, action: &str) {
    post(app, "tray", action, Value::Null)
}

fn report(message: impl std::fmt::Display) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::home().join("desktop-shell-launch.log"))
    {
        let _ = writeln!(file, "[native] {message}");
    }
}

fn open_dsh(config: &Value) -> Result<Option<std::path::PathBuf>, String> {
    pwa::open(&backend::open_url(config), &config["overlay"])
}

fn deliver(cfg: Value, mut frame: Value) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LATEST: AtomicU64 = AtomicU64::new(0);
    let navigation = (frame["type"] == "goto").then(|| LATEST.fetch_add(1, Ordering::Relaxed) + 1);
    thread::spawn(move || {
        let target = if navigation.is_some() {
            match open_dsh(&cfg) {
                Ok(path) => path,
                Err(e) => {
                    report(&e);
                    show_error("无法打开 DSH", &e);
                    return;
                }
            }
        } else {
            None
        };
        if let Some(id) = navigation {
            frame["focusedOnly"] = json!(true);
            frame["requestId"] = json!(format!("{}-{id}", std::process::id()));
        }
        let ready = || {
            navigation.is_none_or(|id| LATEST.load(Ordering::Relaxed) == id)
                && target.as_deref().is_none_or(pwa::foreground)
        };
        let open = || {
            if let Err(e) = open_dsh(&cfg) {
                report(e);
            }
        };
        if bridge::deliver(&config::home(), frame, open, ready) == 0 {
            report("未找到接收操作的 DSH 页面");
        }
    });
}

fn background(app: AppHandle, action: String, cfg: Value) {
    thread::spawn(move || {
        let progress = |title: &str, message: &str, state: &str| {
            post(
                &app,
                "worker",
                "progress",
                json!({"title":title,"message":message,"state":state}),
            )
        };
        match action.as_str() {
            "launch" => {
                progress("启动 DSH", "正在检查本地服务…", "busy");
                let result =
                    backend::launch_url(&cfg).and_then(|url| pwa::open(&url, &cfg["overlay"]));
                post(&app, "worker", "progress", Value::Null);
                if let Err(e) = result {
                    show_error("无法打开 DSH", &e);
                }
                post(&app, "worker", "launchFinished", Value::Null);
            }
            "promptShortcut" | "shortcut" | "removeShortcut" => {
                if let Err(e) = launcher::manage(&action) {
                    show_error("桌面快捷方式", &e);
                }
                if action == "promptShortcut" {
                    post(&app, "worker", "prompted", Value::Null);
                }
            }
            "open" => {
                if let Err(e) = open_dsh(&cfg) {
                    report(&e);
                    show_error("无法打开 DSH", &e);
                }
            }
            "repo" => {
                if let Err(e) =
                    open::that("https://github.com/lzd-loostone/dsh-clean-desktop-shell")
                {
                    report(e);
                }
            }
            "update" => {
                let _ = update::check(progress);
            }
            "folder" => {
                let mut picker = rfd::FileDialog::new().set_title("选择 dsh 后端安装文件夹");
                if let Some(dir) = cfg["backendPath"]
                    .as_str()
                    .map(std::path::PathBuf::from)
                    .or_else(backend::detect_folder)
                {
                    picker = picker.set_directory(dir);
                }
                if let Some(folder) = picker.pick_folder() {
                    post(&app, "worker", "folder", json!(folder));
                    let msg = if backend::valid_folder(&folder) {
                        "已找到 dsh，安装文件夹已设置。"
                    } else {
                        "文件夹内未找到 dsh，请检查安装目录。"
                    };
                    rfd::MessageDialog::new()
                        .set_title("后端安装文件夹")
                        .set_description(msg)
                        .show();
                }
            }
            "start" | "restart" | "stop" | "detect" => {
                let title = match action.as_str() {
                    "start" => "启动后端",
                    "stop" => "关闭后端",
                    "restart" => "重启后端",
                    _ => "自动探测后端",
                };
                progress(title, "请稍候…", "busy");
                match backend::action(&action, &cfg) {
                    Ok(()) => post(&app, "worker", "progress", Value::Null),
                    Err(e) => {
                        progress(title, &e, "error");
                        rfd::MessageDialog::new()
                            .set_title(title)
                            .set_description(e)
                            .set_level(rfd::MessageLevel::Error)
                            .show();
                    }
                }
            }
            _ => return,
        }
        send(&app, "refresh");
    });
}

fn show_error(title: &str, message: &str) {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(message)
        .set_level(rfd::MessageLevel::Error)
        .show();
}

fn start(launch: bool) -> Result<(), Box<dyn std::error::Error>> {
    if launch && launcher::dispatch()? {
        return Ok(());
    }
    let Some(desktop) = ui::Desktop::start(launch)? else {
        return Ok(());
    };
    let (tx, rx) = mpsc::channel();
    let app = AppHandle {
        tx,
        owner: desktop.owner as usize,
    };
    let cfg = config::load();
    if launch {
        send(&app, "launch");
    } else if cfg["shortcutPrompted"] != true && launcher::path().is_file() {
        send(&app, "promptShortcut");
    }
    let handle = app.clone();
    backend::watch(
        cfg.clone(),
        move || send(&handle, "refresh"),
        || deliver(Value::Null, json!({"type":"reload"})),
    );
    overlay::run(app, desktop, rx, cfg)
}
fn main() {
    let launch = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--launch");
    if let Err(e) = start(launch) {
        if launch {
            show_error("无法启动 DSH", &e.to_string());
        }
        report(e);
        std::process::exit(1)
    }
}
