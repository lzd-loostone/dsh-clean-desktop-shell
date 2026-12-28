use serde_json::Value;
use std::{mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, PostMessageW,
            SetForegroundWindow, TrackPopupMenu, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP,
            MF_SEPARATOR, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
        },
    },
};

pub const CALLBACK: u32 = WM_APP + 5;
const ICON_ID: u32 = 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn status_label(status: &Value) -> String {
    match status.get("status").and_then(Value::as_str).unwrap_or("") {
        "running" => format!(
            "运行中 (PID {})",
            status
                .get("pid")
                .and_then(Value::as_u64)
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "外部".into())
        ),
        "starting" => "启动中…".into(),
        "error" => format!(
            "错误：{}",
            status
                .get("error")
                .and_then(Value::as_str)
                .filter(|error| !error.is_empty())
                .unwrap_or("未知")
        ),
        _ => "未运行".into(),
    }
}

fn backend_enabled(status: &str) -> (bool, bool) {
    let active = matches!(status, "running" | "starting");
    (!active, active)
}

fn action_for_command(command: u32) -> Option<&'static str> {
    match command {
        1 => Some("open"),
        2 => Some("toggle"),
        3 => Some("settings"),
        4 => Some("reset"),
        5 => Some("start"),
        6 => Some("restart"),
        7 => Some("stop"),
        8 => Some("detect"),
        9 => Some("folder"),
        10 => Some("update"),
        11 => Some("repo"),
        12 => Some("quit"),
        13 => Some("shortcut"),
        14 => Some("removeShortcut"),
        _ => None,
    }
}

pub fn install(hwnd: HWND) -> Result<(), String> {
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        if module.is_null() {
            return Err("无法获取程序模块".into());
        }
        let icon = LoadIconW(module, 1usize as *const u16);
        if icon.is_null() {
            return Err("无法加载托盘图标资源".into());
        }
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = ICON_ID;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = icon;
        let mut tip = [0u16; 128];
        for (dst, src) in tip.iter_mut().zip("DSH Clean Desktop Shell".encode_utf16()) {
            *dst = src;
        }
        data.szTip = tip;
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return Err("无法添加系统托盘图标".into());
        }
    }
    Ok(())
}

pub fn remove(hwnd: HWND) {
    let mut data = NOTIFYICONDATAW::default();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = ICON_ID;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

unsafe fn append(menu: HMENU, flags: u32, id: usize, text: &str) -> bool {
    AppendMenuW(menu, flags, id, wide(text).as_ptr()) != 0
}

pub fn menu(hwnd: HWND, enabled: bool) -> Option<&'static str> {
    let owned = matches!(
        crate::shortcut::status(&crate::launcher::path()),
        Ok(crate::shortcut::Status::Owned)
    );
    let status = crate::backend::status();
    let (can_start, can_stop) =
        backend_enabled(status.get("status").and_then(Value::as_str).unwrap_or(""));
    unsafe {
        let root = CreatePopupMenu();
        if root.is_null() {
            return None;
        }
        let overlay = CreatePopupMenu();
        if overlay.is_null() {
            DestroyMenu(root);
            return None;
        }
        let mut attached = false;
        let ok = append(
            overlay,
            MF_STRING | if enabled { MF_CHECKED } else { 0 },
            2,
            "显示悬浮窗",
        ) && append(overlay, MF_STRING, 3, "设置…")
            && append(overlay, MF_STRING, 4, "重置位置")
            && append(root, MF_STRING, 1, "打开 DSH 网页")
            && {
                attached = append(root, MF_POPUP, overlay as usize, "任务悬浮窗");
                attached
            }
            && AppendMenuW(root, MF_SEPARATOR, 0, ptr::null()) != 0
            && append(
                root,
                MF_STRING | MF_GRAYED,
                0,
                &format!("后端：{}", status_label(&status)),
            )
            && append(
                root,
                MF_STRING | if can_start { 0 } else { MF_GRAYED },
                5,
                "启动后端",
            )
            && append(
                root,
                MF_STRING | if can_stop { 0 } else { MF_GRAYED },
                6,
                "重启后端",
            )
            && append(
                root,
                MF_STRING | if can_stop { 0 } else { MF_GRAYED },
                7,
                "关闭后端",
            )
            && AppendMenuW(root, MF_SEPARATOR, 0, ptr::null()) != 0
            && append(root, MF_STRING, 8, "自动探测后端")
            && append(root, MF_STRING, 9, "设置后端安装文件夹…")
            && AppendMenuW(root, MF_SEPARATOR, 0, ptr::null()) != 0
            && append(
                root,
                MF_STRING,
                13,
                if owned {
                    "修复桌面快捷方式"
                } else {
                    "创建桌面快捷方式"
                },
            )
            && (!owned || append(root, MF_STRING, 14, "删除桌面快捷方式"))
            && AppendMenuW(root, MF_SEPARATOR, 0, ptr::null()) != 0
            && append(root, MF_STRING, 10, "检查更新…")
            && append(root, MF_STRING, 11, "仓库主页")
            && AppendMenuW(root, MF_SEPARATOR, 0, ptr::null()) != 0
            && append(root, MF_STRING, 12, "退出");
        let mut point = POINT { x: 0, y: 0 };
        let command = if ok && GetCursorPos(&mut point) != 0 {
            SetForegroundWindow(hwnd);
            let selected = TrackPopupMenu(
                root,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                ptr::null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            selected as u32
        } else {
            0
        };
        if !attached {
            DestroyMenu(overlay);
        }
        DestroyMenu(root);
        action_for_command(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_labels_match_electron() {
        assert_eq!(
            status_label(&json!({"status":"running", "pid":42})),
            "运行中 (PID 42)"
        );
        assert_eq!(
            status_label(&json!({"status":"running", "pid":null})),
            "运行中 (PID 外部)"
        );
        assert_eq!(status_label(&json!({"status":"starting"})), "启动中…");
        assert_eq!(
            status_label(&json!({"status":"error", "error":"失败"})),
            "错误：失败"
        );
        assert_eq!(
            status_label(&json!({"status":"error", "error":""})),
            "错误：未知"
        );
        assert_eq!(status_label(&json!({"status":"stopped"})), "未运行");
    }

    #[test]
    fn commands_map_to_requested_actions() {
        for (id, action) in [
            "open",
            "toggle",
            "settings",
            "reset",
            "start",
            "restart",
            "stop",
            "detect",
            "folder",
            "update",
            "repo",
            "quit",
            "shortcut",
            "removeShortcut",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(action_for_command(id as u32 + 1), Some(*action));
        }
        assert_eq!(action_for_command(0), None);
        assert_eq!(action_for_command(99), None);
    }

    #[test]
    fn backend_actions_follow_status() {
        assert_eq!(backend_enabled("running"), (false, true));
        assert_eq!(backend_enabled("starting"), (false, true));
        assert_eq!(backend_enabled("stopped"), (true, false));
        assert_eq!(backend_enabled("error"), (true, false));
    }
}
