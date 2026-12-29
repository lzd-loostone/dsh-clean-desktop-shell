use crate::{
    ball, bubble, canvas::Canvas, card, editor::Editor, form::Form, layout::Area, panels, tray,
    Event,
};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
        },
    },
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Point = (i32, i32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(self, (x, y): Point) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
#[derive(Clone, PartialEq)]
pub struct Hit {
    r: Rect,
    action: String,
    value: Value,
}
impl Hit {
    pub fn new(r: Rect, action: &str, value: Value) -> Self {
        Self {
            r,
            action: action.to_owned(),
            value,
        }
    }
    fn slider(&self, x: i32) -> Value {
        let t = ((x - self.r.x - 7) as f64 / (self.r.w - 14).max(1) as f64).clamp(0., 1.);
        match self.value.as_str() {
            Some("opacity") => json!({"opacity":(20.+80.*t).round()/100.}),
            Some("fontSize") => json!({"fontSize":(11.+7.*t).round()}),
            Some("orbSize") => json!({"orbSize":(40.+56.*t).round()}),
            _ => json!({"bubbleTimeout":(2.+13.*t).round()*1000.}),
        }
    }
}
fn pick(hits: &[Hit], p: Point) -> Option<&Hit> {
    hits.iter().rev().find(|h| h.r.contains(p))
}
fn point(l: isize, s: f64) -> Point {
    let dip = |x: i16| (x as f64 / s).floor() as i32;
    (dip(l as i16), dip((l >> 16) as i16))
}
#[derive(Default)]
pub struct View {
    pub cfg: Value,
    pub state: Value,
    pub phase: f32,
    pub shift: f32,
    pub scroll: i32,
    pub pressed: bool,
    pub hover: Option<Point>,
    pub form: Form,
    pub flashes: HashMap<String, f32>,
}
impl View {
    pub fn over(&self, r: Rect) -> bool {
        self.hover.is_some_and(|p| r.contains(p))
    }
}
pub fn cursor() -> Result<Point> {
    unsafe {
        let mut p = POINT::default();
        if GetCursorPos(&mut p) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok((p.x, p.y))
    }
}
pub fn area(p: Option<Point>) -> Result<Area> {
    unsafe {
        let (x, y) = p.unwrap_or_default();
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetMonitorInfoW(m, &mut info) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let r = info.rcWork;
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Ok(Area {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            scale: dx.max(1) as f64 / 96.,
        })
    }
}
// No mutable controller reference crosses a re-entrant Windows callback.
pub struct Message(pub HWND, pub u32, pub usize, pub isize);
thread_local! {static QUEUE:RefCell<VecDeque<Message>>=const{RefCell::new(VecDeque::new())};}
pub fn pop() -> Option<Message> {
    QUEUE.with(|q| q.borrow_mut().pop_front())
}
const OPEN: u32 = WM_APP + 6;
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_MOUSEMOVE
        | WM_MOUSELEAVE
        | WM_LBUTTONDOWN
        | WM_LBUTTONUP
        | WM_RBUTTONUP
        | WM_MOUSEWHEEL
        | WM_CAPTURECHANGED
        | WM_KILLFOCUS
        | WM_COMMAND
        | WM_CLOSE
        | WM_KEYDOWN
        | WM_DISPLAYCHANGE
        | WM_DPICHANGED
        | tray::CALLBACK
        | OPEN
        | 0xc000..=0xffff => {
            QUEUE.with(|q| q.borrow_mut().push_back(Message(hwnd, msg, wp, lp)));
            if msg < 0xc000 {
                return 0;
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
const CLASS: *const u16 = w!("DSH.Clean.Shell.Native");
pub struct Desktop {
    pub owner: HWND,
    mutex: HANDLE,
    taskbar: u32,
}
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            tray::remove(self.owner);
            DestroyWindow(self.owner);
            CloseHandle(self.mutex);
        }
    }
}
impl Desktop {
    pub fn start(launch: bool) -> Result<Option<Self>> {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mutex = CreateMutexW(null(), 0, w!(r"Local\DSH.Clean.Shell.Native"));
            if mutex.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(mutex);
                if launch {
                    // The first process can hold the mutex before creating its owner window.
                    for _ in 0..40 {
                        let owner = FindWindowW(CLASS, w!("DSH Shell Owner"));
                        if !owner.is_null() && PostMessageW(owner, OPEN, 0, 0) != 0 {
                            return Ok(None);
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    return Err("未能唤醒现有桌面壳，请从托盘退出后重试。".into());
                }
                return Ok(None);
            }
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: module,
                lpszClassName: CLASS,
                lpfnWndProc: Some(proc),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("DSH Shell Owner"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if owner.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let desktop = Self {
                owner,
                mutex,
                taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
            };
            tray::install(owner)?;
            Ok(Some(desktop))
        }
    }
    pub fn handle(
        &self,
        Message(_, msg, _, lp): Message,
        enabled: bool,
    ) -> Result<Option<&'static str>> {
        Ok(match msg {
            OPEN => Some("launch"),
            tray::CALLBACK => match lp as u32 {
                WM_LBUTTONUP => Some("open"),
                WM_RBUTTONUP => tray::menu(self.owner, enabled),
                _ => None,
            },
            m if m == self.taskbar => {
                tray::install(self.owner)?;
                None
            }
            WM_DISPLAYCHANGE => Some("layout"),
            _ => None,
        })
    }
}
pub fn pump(wait: Duration, edit: HWND) -> bool {
    unsafe {
        MsgWaitForMultipleObjectsEx(
            0,
            null(),
            wait.as_nanos().div_ceil(1_000_000).min(1000) as u32,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
        let mut m = MSG::default();
        for _ in 0..64 {
            if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if m.message == WM_QUIT {
                return false;
            }
            if !edit.is_null()
                && m.hwnd == edit
                && m.message == WM_KEYDOWN
                && matches!(m.wParam, 13 | 27)
            {
                let owner = GetWindow(edit, GW_OWNER);
                QUEUE.with(|q| {
                    q.borrow_mut()
                        .push_back(Message(owner, WM_KEYDOWN, m.wParam, 0))
                });
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        true
    }
}
fn upload(hwnd: HWND, (x, y): Point, w: i32, h: i32, pixels: &[u8]) -> Result<()> {
    unsafe {
        let len = w as usize * h as usize * 4;
        if pixels.len() != len {
            return Err("画布尺寸不匹配".into());
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let mut bits = null_mut();
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return Err("无法创建窗口位图".into());
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), len);
        let old = SelectObject(dc, bitmap);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE { cx: w, cy: h },
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        );
        let err = std::io::Error::last_os_error();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        if ok == 0 {
            return Err(err.into());
        }
        Ok(())
    }
}
pub struct Window {
    pub hwnd: HWND,
    id: &'static str,
    pub pos: Point,
    size: (i32, i32),
    scale: f64,
    pub visible: bool,
    pub view: View,
    hits: Vec<Hit>,
    down: Option<Hit>,
    pub editor: Editor,
    canvas: Option<Canvas>,
    ring_frames: HashMap<u8, Vec<u8>>,
    dirty: bool,
    start: Instant,
    last: Instant,
    hover_row: Value,
    flash_time: Instant,
}
impl Drop for Window {
    fn drop(&mut self) {
        self.editor = Editor::default();
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
impl Window {
    pub fn new(id: &'static str, cfg: &Value) -> Result<Self> {
        let a = area(cursor().ok())?;
        let size = match id {
            "settings" => (344, panels::SETTINGS_H),
            "progress" => (420, 148),
            _ => (72, 72),
        };
        let pos = (
            a.x + (a.w - a.px(size.0)) / 2,
            a.y + (a.h - a.px(size.1)) / 2,
        );
        let title: Vec<u16> = format!("DSH Shell: {id}\0").encode_utf16().collect();
        let flags = WS_EX_TOOLWINDOW
            | WS_EX_LAYERED
            | WS_EX_TOPMOST
            | if matches!(id, "menu" | "settings") {
                0
            } else {
                WS_EX_NOACTIVATE
            };
        let hwnd = unsafe {
            CreateWindowExW(
                flags,
                CLASS,
                title.as_ptr(),
                WS_POPUP,
                pos.0,
                pos.1,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let now = Instant::now();
        Ok(Self {
            hwnd,
            id,
            pos,
            size,
            scale: a.scale,
            visible: false,
            view: View {
                cfg: cfg.clone(),
                ..Default::default()
            },
            hits: vec![],
            down: None,
            editor: Editor::default(),
            canvas: None,
            ring_frames: HashMap::new(),
            dirty: true,
            start: now,
            last: now,
            hover_row: Value::Null,
            flash_time: now,
        })
    }
    pub fn place(&mut self, a: Area, pos: Point, w: i32, h: i32) {
        if self.scale != a.scale || self.size != (w, h) {
            self.canvas = None;
            self.ring_frames.clear();
        }
        if self.pos != pos || self.scale != a.scale || self.size != (w, h) {
            self.pos = pos;
            self.scale = a.scale;
            self.size = (w, h);
            self.dirty = true;
        }
    }
    pub fn state(&mut self, state: Value) {
        if state == self.view.state {
            return;
        }
        if self.id == "approval" {
            if self.view.state["sessionId"] != state["sessionId"]
                || self.view.state["sinceTs"] != state["sinceTs"]
            {
                self.view.scroll = 0;
                self.down = None
            }
            self.view.form.sync(&state);
        }
        if self.id == "bubble" {
            for r in state["rows"].as_array().into_iter().flatten() {
                if !self.view.state["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|old| old["id"] == r["id"] && old["kind"] == r["kind"])
                {
                    if let Some(id) = r["id"].as_str() {
                        self.view
                            .flashes
                            .insert(id.into(), -self.flash_time.elapsed().as_secs_f32());
                    }
                }
            }
        }
        self.ring_frames.clear();
        self.view.state = state;
        self.dirty = true;
    }
    pub fn configure(&mut self, cfg: &Value) {
        self.ring_frames.clear();
        self.view.cfg = cfg.clone();
        self.dirty = true;
    }
    pub fn hide(&mut self) {
        self.visible = false;
        self.down = None;
        self.view.pressed = false;
        self.view.hover = None;
        self.hover_row = Value::Null;
        self.editor = Editor::default();
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    pub fn reveal(&mut self) -> Result<()> {
        let first = !self.visible;
        self.visible = true;
        self.dirty |= first;
        self.frame()?;
        unsafe {
            if first {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            if matches!(self.id, "menu" | "settings") {
                SetForegroundWindow(self.hwnd);
            }
        }
        Ok(())
    }
    pub fn top(&self) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    pub fn frame(&mut self) -> Result<bool> {
        if !self.visible {
            return Ok(false);
        }
        let v = &mut self.view;
        let s = &v.state;
        let dt = self.last.elapsed().as_secs_f32();
        let mut animate = false;
        let mut frame = None;
        v.phase = self.start.elapsed().as_secs_f32();
        if self.id == "overlay" {
            let end = if s["docked"] != true {
                0.
            } else if s["side"] == "left" {
                -0.5
            } else {
                0.5
            };
            if v.shift != end {
                let step = dt.min(0.04) * 3.;
                v.shift += (end - v.shift).clamp(-step, step);
                self.dirty = true;
            }
            if v.shift == end && s["breathing"] != true {
                frame = ball::ring_frame(s["mode"].as_str().unwrap_or(""), v.phase).map(|(i, _)| i);
            }
            animate = v.shift != end || frame.is_some() || s["breathing"] == true;
        }
        if self.id == "bubble" {
            animate = !v.flashes.is_empty()
                || s["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|r| r["ring"]["visible"] == true);
        }
        if self.id == "progress" && s["state"] == "busy" {
            animate = true;
        }
        if !self.dirty && (!animate || dt < 0.03) {
            return Ok(animate);
        }
        let px = |d: i32| (d as f64 * self.scale).round() as i32;
        let (w, h) = self.size;
        if let Some(pixels) = frame.and_then(|i| self.ring_frames.get(&i)) {
            upload(self.hwnd, self.pos, px(w), px(h), pixels)?;
            self.last = Instant::now();
            self.dirty = false;
            return Ok(animate);
        }
        let elapsed = self.flash_time.elapsed().as_secs_f32();
        self.flash_time = Instant::now();
        v.flashes.retain(|_, age| {
            *age += elapsed;
            *age < 2.0
        });
        let mut c = match self.canvas.take() {
            Some(mut c) if (c.width, c.height) == (w, h) => {
                c.clear();
                c
            }
            _ => Canvas::new(w, h, self.scale)?,
        };
        self.hits = match self.id {
            "overlay" => ball::draw(&mut c, v),
            "bubble" => bubble::draw(&mut c, v),
            "approval" => card::draw(&mut c, v),
            "menu" => panels::menu(&mut c, v),
            "settings" => panels::settings(&mut c, v),
            _ => panels::progress(&mut c, v),
        };
        let pixels = c.pixels();
        upload(self.hwnd, self.pos, px(w), px(h), pixels)?;
        if let Some(i) = frame.filter(|_| pixels.len() * 45 <= 16 * 1024 * 1024) {
            self.ring_frames.insert(i, pixels.to_vec());
        }
        self.canvas = Some(c);
        if self.id == "approval" {
            self.editor.sync(self.hwnd, card::input(v), self.scale)?;
        }
        self.dirty = false;
        self.last = Instant::now();
        Ok(animate)
    }
    pub fn over_editor(&self) -> bool {
        let edit = self.editor.hwnd();
        !edit.is_null()
            && cursor().is_ok_and(|(x, y)| unsafe { WindowFromPoint(POINT { x, y }) == edit })
    }
    pub fn message(&mut self, Message(_, msg, wp, lp): Message) -> Vec<Event> {
        let mut out = vec![];
        let id = self.id;
        let mut send = |action: &str, value: Value| {
            out.push(Event {
                source: id.into(),
                action: action.into(),
                value,
            })
        };
        let p = point(lp, self.scale);
        let hit = pick(&self.hits, p).cloned();
        let mut act = None;
        match msg {
            WM_MOUSEMOVE => {
                if self.view.hover.is_none() {
                    send("hover", json!(true));
                }
                unsafe {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                self.dirty |= self.view.hover != Some(p);
                self.view.hover = Some(p);
                if id == "bubble" {
                    let row = hit
                        .as_ref()
                        .filter(|h| h.action == "row")
                        .map(|h| h.value.clone())
                        .unwrap_or_default();
                    if self.hover_row != row {
                        self.hover_row = row.clone();
                        send("detail", row)
                    }
                }
                if self.view.pressed {
                    if id == "overlay" {
                        send("move", Value::Null)
                    } else if let Some(h) = self.down.as_ref().filter(|h| h.action == "slider") {
                        send("set", h.slider(p.0))
                    }
                }
            }
            WM_MOUSELEAVE => {
                self.view.hover = None;
                self.dirty = true;
                send("hover", json!(false));
                if id == "bubble" {
                    self.hover_row = Value::Null;
                    send("detail", Value::Null)
                }
            }
            WM_LBUTTONDOWN => {
                if hit.as_ref().is_some_and(|h| h.action == "drag") {
                    unsafe {
                        SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, HTCAPTION as _, 0);
                        let mut r = RECT::default();
                        GetWindowRect(self.hwnd, &mut r);
                        self.pos = (r.left, r.top);
                    }
                    return out;
                }
                self.down = hit;
                self.view.pressed = true;
                unsafe {
                    SetCapture(self.hwnd);
                }
                if id == "overlay" {
                    send("down", Value::Null)
                } else if let Some(h) = self.down.as_ref().filter(|h| h.action == "slider") {
                    send("set", h.slider(p.0))
                }
            }
            WM_LBUTTONUP if self.view.pressed => {
                self.view.pressed = false;
                unsafe {
                    ReleaseCapture();
                }
                if id == "overlay" {
                    send("up", Value::Null)
                } else if let Some(h) = self.down.take() {
                    if h.action == "slider" {
                        send("set", h.slider(p.0))
                    } else if Some(&h) == hit.as_ref() {
                        if id == "approval" {
                            act = Some((h.action, h.value))
                        } else {
                            send(&h.action, h.value)
                        }
                    }
                }
            }
            WM_CAPTURECHANGED if self.view.pressed => {
                self.down = None;
                self.view.pressed = false;
                send("cancel", Value::Null)
            }
            WM_RBUTTONUP => send("context", Value::Null),
            WM_KILLFOCUS if id == "menu" => send("close", Value::Null),
            WM_CLOSE => send("close", Value::Null),
            WM_KEYDOWN if wp == 27 => send("close", Value::Null),
            WM_KEYDOWN if wp == 13 && id == "approval" => {
                act = Some(("submit".into(), Value::Null))
            }
            WM_COMMAND
                if id == "approval"
                    && (wp >> 16) == EN_CHANGE as usize
                    && lp != 0
                    && lp as HWND == self.editor.hwnd() =>
            {
                self.view.form.input(self.editor.text());
                self.dirty = true
            }
            WM_MOUSEWHEEL if id == "approval" => {
                let delta = (wp >> 16) as i16 as i32;
                self.view.scroll =
                    (self.view.scroll - delta * 36 / 120).clamp(0, card::max_scroll(&self.view));
                self.dirty = true
            }
            WM_DPICHANGED if matches!(id, "settings" | "progress") => {
                self.canvas = None;
                self.scale = (wp & 65535) as f64 / 96.;
                self.dirty = true
            }
            _ => {}
        }
        if let Some((a, v)) = act {
            let page = self.view.form.page;
            if let Some(payload) = self.view.form.handle(&a, &v) {
                send("act", payload)
            }
            if page != self.view.form.page {
                self.view.scroll = 0;
            }
            self.dirty = true;
            send("redraw", Value::Null);
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_question_editor_and_approval_hits() {
        unsafe {
            let wc = WNDCLASSW {
                hInstance: GetModuleHandleW(null()),
                lpszClassName: CLASS,
                lpfnWndProc: Some(proc),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&wc), 0);
        }
        let mut win = Window::new("approval", &json!({})).unwrap();
        win.state(json!({"sessionId":"fixture","kind":"question","sinceTs":101,"pages":[{"id":"1","q":"选择名称"}]}));
        win.pos = (-20000, -20000);
        win.size = (320, card::height(&win.view));
        win.scale = 1.0;
        win.visible = true;
        win.frame().unwrap();
        let edit = win.editor.hwnd();
        assert!(!edit.is_null());
        unsafe {
            assert_ne!(SetWindowTextW(edit, w!("中文测试")), 0);
        }
        while let Some(m) = pop() {
            win.message(m);
        }
        assert_eq!(win.view.form.text(), "中文测试");
        let ev = win.message(Message(win.hwnd, WM_KEYDOWN, 13, 0));
        assert_eq!(ev[0].value["answers"][0]["custom"], "中文测试");
        win.state(json!({"sessionId":"fixture","kind":"approval","sinceTs":102,"toolName":"pwsh","reason":"检查本地构建"}));
        win.size.1 = card::height(&win.view);
        win.frame().unwrap();
        assert!(win.editor.hwnd().is_null());
        let xy = ((win.size.1 - 32) as isize) << 16 | 230;
        win.message(Message(win.hwnd, WM_LBUTTONDOWN, 0, xy));
        let ev = win.message(Message(win.hwnd, WM_LBUTTONUP, 0, xy));
        assert_eq!(ev[0].value, json!({"id":"fixture","action":"allow"}));
        win.hide();
    }
    #[test]
    fn launch_tab_emits_browser_and_window_choices_at_high_dpi() {
        let mut canvas = crate::canvas::Canvas::new(344, panels::SETTINGS_H, 1.5).unwrap();
        let mut view = View::default();
        let general = panels::settings(&mut canvas, &view);
        let tab = pick(&general, (206, 65)).unwrap();
        assert_eq!((&*tab.action, &tab.value), ("page", &json!("launch")));
        view.state = json!({"page":tab.value,"browsers":[{"id":"ego","label":"ego lite"}]});
        view.cfg = json!({"browser":"system","appWindow":true});
        let hits = panels::settings(&mut canvas, &view);
        assert_eq!(
            pick(&hits, (100, 155)).unwrap().value,
            json!({"browser":"ego"})
        );
        assert_eq!(
            pick(&hits, (295, 387)).unwrap().value,
            json!({"appWindow":false})
        );
        assert_eq!(pick(&hits, (80, 65)).unwrap().value, "general");
        assert!(hits.iter().all(|h| h.action != "slider"));
    }
    #[test]
    fn close_background_does_not_swallow_buttons() {
        let r = Rect::new(2, 2, 20, 20);
        let hits = [
            Hit::new(r, "close", Value::Null),
            Hit::new(Rect::new(4, 4, 8, 8), "row", json!("id")),
        ];
        assert_eq!(pick(&hits, (4, 4)).unwrap().action, "row");
        assert_eq!(pick(&hits, (12, 4)).unwrap().action, "close");
        assert!(pick(&hits, (22, 3)).is_none());
    }
    #[test]
    fn slider_capture_clamps_outside_window() {
        let h = Hit::new(Rect::new(10, 0, 114, 16), "slider", json!("opacity"));
        assert_eq!(h.slider(-1), json!({"opacity":0.2}));
        assert_eq!(h.slider(67), json!({"opacity":0.6}));
        assert_eq!(h.slider(500), json!({"opacity":1.0}));
    }
    #[test]
    fn drag_coordinates_are_signed() {
        assert_eq!(point(0xfffefffb, 1.), (-5, -2));
    }
}
