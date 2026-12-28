use crate::ui::Rect;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowTextLengthW, GetWindowTextW, IsWindow, SetWindowPos,
    SetWindowTextW, ShowWindow, ES_AUTOHSCROLL, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWNOACTIVATE,
    WS_BORDER, WS_EX_TOOLWINDOW, WS_POPUP,
};

fn scaled_rect(rect: Rect, scale: f64) -> Rect {
    let px = |n: i32| (n as f64 * scale).round() as i32;
    Rect::new(px(rect.x), px(rect.y), px(rect.w), px(rect.h))
}

fn needs_update(current: &str, requested: &str) -> bool {
    current != requested
}

pub struct Editor {
    hwnd: HWND,
    owner: HWND,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            hwnd: null_mut(),
            owner: null_mut(),
        }
    }
}

impl Editor {
    fn close(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                if IsWindow(self.hwnd) != 0 {
                    DestroyWindow(self.hwnd);
                }
            }
            self.hwnd = null_mut();
            self.owner = null_mut();
        }
    }

    pub fn sync(
        &mut self,
        owner: HWND,
        input: Option<(Rect, String)>,
        scale: f64,
    ) -> Result<(), String> {
        let Some((rect, text)) = input else {
            self.close();
            return Ok(());
        };
        if owner.is_null() || !scale.is_finite() || scale <= 0.0 {
            return Err("无效的编辑框窗口或缩放比例".into());
        }
        if self.owner != owner || (!self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) == 0 }) {
            self.close();
        }
        let rect = scaled_rect(rect, scale);
        let mut origin = POINT {
            x: rect.x,
            y: rect.y,
        };
        if unsafe { ClientToScreen(owner, &mut origin) } == 0 {
            return Err("无法获取编辑框屏幕坐标".into());
        }
        if self.hwnd.is_null() {
            let class: Vec<u16> = "EDIT".encode_utf16().chain(Some(0)).collect();
            let initial: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    initial.as_ptr(),
                    WS_POPUP | WS_BORDER | ES_AUTOHSCROLL as u32,
                    origin.x,
                    origin.y,
                    rect.w,
                    rect.h,
                    owner,
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            if hwnd.is_null() {
                return Err("无法创建原生编辑框".into());
            }
            self.hwnd = hwnd;
            self.owner = owner;
            unsafe {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        } else {
            if needs_update(&self.text(), &text) {
                let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                if unsafe { SetWindowTextW(self.hwnd, wide.as_ptr()) } == 0 {
                    return Err("无法更新编辑框文本".into());
                }
            }
            if unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    origin.x,
                    origin.y,
                    rect.w,
                    rect.h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )
            } == 0
            {
                return Err("无法移动编辑框".into());
            }
        }
        Ok(())
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn text(&self) -> String {
        if self.hwnd.is_null() {
            return String::new();
        }
        unsafe {
            let len = GetWindowTextLengthW(self.hwnd).max(0) as usize;
            let mut buffer = vec![0u16; len + 1];
            let copied =
                GetWindowTextW(self.hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
            String::from_utf16_lossy(&buffer[..copied])
        }
    }

    pub fn focus(&self) {
        if !self.hwnd.is_null() {
            unsafe {
                SetFocus(self.hwnd);
            }
        }
    }
    pub fn focused(&self) -> bool {
        !self.hwnd.is_null() && unsafe { GetFocus() == self.hwnd }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_logical_rect_to_physical_pixels() {
        let r = scaled_rect(Rect::new(10, 20, 100, 24), 1.5);
        assert_eq!((r.x, r.y, r.w, r.h), (15, 30, 150, 36));
    }

    #[test]
    fn text_is_updated_only_when_changed() {
        assert!(!needs_update("中文输入", "中文输入"));
        assert!(needs_update("中文输入", "中文"));
    }
}
