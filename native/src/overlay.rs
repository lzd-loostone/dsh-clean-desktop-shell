use crate::{
    backend, background, bubble, card, config, deliver,
    display::{self, Display},
    layout::Area,
    report,
    ui::{self, Window},
    AppHandle, Event,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
type Point = (i32, i32);
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Drag {
    start: Point,
    last: Point,
    moved: bool,
}
struct Shell {
    app: AppHandle,
    cfg: Value,
    display: Display,
    full: Value,
    windows: HashMap<&'static str, Window>,
    timers: HashMap<&'static str, Instant>,
    hovering: HashSet<String>,
    docked: bool,
    drag: Option<Drag>,
    slide: Option<(Instant, i32, i32)>,
    bubble: bool,
    detail: Option<String>,
    pending: Option<String>,
    menu: bool,
    launch: crate::launcher::LaunchGate,
    progress: Value,
    quit: bool,
}
pub fn run(app: AppHandle, desktop: ui::Desktop, rx: Receiver<Event>, cfg: Value) -> Result<()> {
    let mut display = Display::new(&config::home());
    let (full, _) = display.refresh();
    let mut shell = Shell {
        app,
        cfg,
        display,
        full,
        windows: HashMap::new(),
        timers: HashMap::new(),
        hovering: HashSet::new(),
        docked: true,
        drag: None,
        slide: None,
        bubble: false,
        detail: None,
        pending: None,
        menu: false,
        launch: Default::default(),
        progress: Value::Null,
        quit: false,
    };
    shell.apply()?;
    shell.after("tick", 1000);
    shell.after("top", 400);
    println!("DSH_SHELL_READY");
    while !shell.quit {
        while let Some(m) = ui::pop() {
            let result = if m.0 == desktop.owner {
                if let Some(action) = desktop.handle(m, shell.enabled())? {
                    shell.action(action)
                } else {
                    Ok(())
                }
            } else {
                shell.input(m)
            };
            if let Err(e) = result {
                report(e);
            }
        }
        for ev in rx.try_iter() {
            if let Err(e) = shell.event(ev) {
                report(e)
            }
        }
        let now = Instant::now();
        while let Some(key) = shell
            .timers
            .iter()
            .find_map(|(&k, &t)| (t <= now).then_some(k))
        {
            shell.timers.remove(key);
            if let Err(e) = shell.timeout(key) {
                report(e)
            }
        }
        let mut wait = shell
            .timers
            .values()
            .min()
            .map(|x| x.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(1));
        for w in shell.windows.values_mut() {
            if w.frame()? {
                wait = wait.min(Duration::from_millis(32));
            }
        }
        let edit = shell
            .windows
            .get("approval")
            .map(|w| w.editor.hwnd())
            .unwrap_or_default();
        if !ui::pump(wait, edit) {
            break;
        }
    }
    Ok(())
}
impl Shell {
    fn input(&mut self, m: ui::Message) -> Result<()> {
        let Some(w) = self
            .windows
            .values_mut()
            .find(|w| w.hwnd == m.0 && w.visible)
        else {
            return Ok(());
        };
        let messages = w.message(m);
        for ev in messages {
            self.event(ev)?;
        }
        Ok(())
    }
    fn after(&mut self, key: &'static str, ms: u64) {
        self.timers
            .insert(key, Instant::now() + Duration::from_millis(ms));
    }
    fn overlay(&self) -> &Value {
        &self.cfg["overlay"]
    }
    fn enabled(&self) -> bool {
        self.overlay()["enabled"] == true
    }
    fn snap(&self) -> bool {
        self.overlay()["edgeSnap"] == true
    }
    fn size(&self) -> i32 {
        self.overlay()["orbSize"].as_i64().unwrap_or(56) as i32 + 16
    }
    fn ensure(&mut self, id: &'static str) -> Result<&mut Window> {
        let cfg = &self.cfg["overlay"];
        Ok(match self.windows.entry(id) {
            std::collections::hash_map::Entry::Vacant(v) => v.insert(Window::new(id, cfg)?),
            std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
        })
    }
    fn hide(&mut self, id: &'static str) -> Result<()> {
        self.hovering.remove(id);
        if let Some(w) = self.windows.get_mut(id) {
            w.hide();
            if id != "overlay" {
                self.after(id, 15000)
            }
        }
        Ok(())
    }
    fn origin(&self) -> Result<Point> {
        Ok(self.windows.get("overlay").ok_or("悬浮球未创建")?.pos)
    }
    fn apply(&mut self) -> Result<()> {
        let cfg = self.overlay();
        if self.enabled() {
            let s = self.size();
            let pos = &cfg["pos"];
            let saved = pos["x"]
                .as_i64()
                .zip(pos["y"].as_i64())
                .map(|(x, y)| (x as i32, y as i32));
            let a = ui::area(self.origin().ok().or(saved))?;
            let x = if self.snap() && cfg["side"] == "left" {
                a.x
            } else {
                a.x + a.w - a.px(s)
            };
            let y = cfg["anchorY"]
                .as_i64()
                .map_or(a.y + a.px(16), |v| a.to_physical((a.x, v as i32)).1);
            let (x, y) = if self.snap() {
                (x, y)
            } else {
                saved.map(|p| a.to_physical(p)).unwrap_or((x, y))
            };
            let w = self.ensure("overlay")?;
            w.place(a, a.clamp(x, y, s, s), s, s);
        } else {
            self.close()?;
            self.menu = false;
            self.hide("menu")?;
            self.hide("overlay")?;
        }
        for w in self.windows.values_mut() {
            w.configure(&self.cfg["overlay"]);
        }
        self.render()?;
        if self.enabled() {
            self.ensure("overlay")?.reveal()?;
        }
        Ok(())
    }
    fn save(&mut self, patch: Value) -> Result<()> {
        let mut next = self.cfg.clone();
        config::patch(&mut next, &patch);
        config::save(&next)?;
        self.cfg = next;
        Ok(())
    }
    fn settings(&mut self, mut patch: Value) -> Result<()> {
        if patch["edgeSnap"].is_boolean() && patch["edgeSnap"] != self.overlay()["edgeSnap"] {
            self.docked = patch["edgeSnap"] == true;
            if let Ok((x, y)) = self.origin() {
                if self.docked {
                    let a = ui::area(Some((x, y)))?;
                    patch["side"] = json!(self.side(a, x));
                    patch["anchorY"] = json!(a.to_logical((x, y)).1);
                    patch["pos"] = Value::Null;
                } else {
                    let (x, y) = ui::area(Some((x, y)))?.to_logical((x, y));
                    patch["pos"] = json!({"x":x,"y":y});
                }
            }
        }
        self.slide = None;
        self.save(patch)?;
        self.apply()?;

        Ok(())
    }
    fn side(&self, a: Area, x: i32) -> &'static str {
        if x + a.px(self.size()) / 2 < a.x + a.w / 2 {
            "left"
        } else {
            "right"
        }
    }
    fn orb(&mut self) -> Result<()> {
        let f = &self.full;
        let cfg = self.overlay();
        let state = json!({"side":cfg["side"],"docked":self.docked && self.snap(),"edgeSnap":self.snap(),"mode":f["mode"],"runningCount":f["runningCount"],"attention":f["attention"],"badge":f["badge"],"breathing":f["breathing"]});
        if let Some(w) = self.windows.get_mut("overlay") {
            w.state(state);
        }
        Ok(())
    }
    fn render(&mut self) -> Result<()> {
        self.orb()?;
        if !self.bubble {
            return Ok(());
        }
        let origin = self.origin()?;
        let a = ui::area(Some(origin))?;
        let s = self.size();
        let rows = self.full["rows"].as_array().unwrap();
        let n = rows.len().min(6);
        let mut state = json!({"rows":&rows[..n],"more":rows.len()-n,"orbSize":s-16,"mode":self.full["mode"],"attention":self.full["attention"],"runningCount":self.full["runningCount"]});
        let h = bubble::height(&state);
        let dock = if self.snap() {
            self.overlay()["side"].as_str()
        } else {
            None
        };
        let (x, y, side) = a.bubble(origin, s, h, dock);
        state["bubbleSide"] = json!(side);
        let w = self.ensure("bubble")?;
        w.place(a, (x, y), 312, h);
        w.state(state);
        w.reveal()?;
        let rows = self.full["rows"].as_array().unwrap();
        if let Some(id) = &self.detail {
            let Some((index, row)) = rows[..n]
                .iter()
                .enumerate()
                .find(|(_, r)| r["id"] == *id && (r["ap"].is_object() || r["q"].is_object()))
            else {
                return self.close_detail();
            };
            let question = row["q"].is_object();
            let mut v = row[if question { "q" } else { "ap" }].clone();
            let right = side == "right";

            v["kind"] = json!(if question { "question" } else { "approval" });
            v["name"] = row["name"].clone();
            v["sessionId"] = json!(id);
            v["sinceTs"] = v["since"].clone();
            v["ageLabel"] = json!(display::age(&v["since"], &self.full["now"]));
            v["tail"] = json!(if right { "left" } else { "right" });
            let w = self.ensure("approval")?;
            w.state(v);
            let dh = card::height(&w.view);
            let row_y = y + a.px(bubble::row_center(index));
            let pos = a.clamp(
                x + a.px(if right { 320 } else { -328 }),
                row_y - a.px(48),
                320,
                dh,
            );
            w.view.state["tailY"] = json!(((row_y - pos.1) as f64 / a.scale).round() as i32);
            w.place(a, pos, 320, dh);
            w.reveal()?;
        }
        Ok(())
    }
    fn refresh(&mut self) -> Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        let (full, popup) = self.display.refresh();
        let changed = full["mode"] != self.full["mode"]
            || full["rows"] != self.full["rows"]
            || full["badge"] != self.full["badge"]
            || full["breathing"] != self.full["breathing"];
        self.full = full;
        if popup && (!self.bubble || self.timers.contains_key("auto")) {
            self.show(true)
        } else if changed || self.detail.is_some() {
            self.render()
        } else {
            Ok(())
        }
    }
    fn show(&mut self, auto: bool) -> Result<()> {
        if self.menu || self.drag.is_some() || !self.enabled() {
            return Ok(());
        }
        self.bubble = true;
        self.docked = false;
        self.timers.remove("hideBubble");
        if auto {
            self.after(
                "auto",
                self.overlay()["bubbleTimeout"].as_u64().unwrap_or(5000),
            );
        }
        self.render()
    }
    fn close_detail(&mut self) -> Result<()> {
        self.pending = None;
        self.timers.remove("detail");
        self.timers.remove("leaveDetail");
        if self.detail.take().is_some() {
            self.hovering.remove("approval");

            self.after("hideDetail", 115);
        }
        Ok(())
    }
    fn close(&mut self) -> Result<()> {
        self.close_detail()?;
        self.hovering.remove("bubble");
        self.timers.remove("auto");
        self.timers.remove("enter");
        self.timers.remove("leave");
        if self.bubble {
            self.bubble = false;

            self.after("hideBubble", 115);
        }
        self.after("dock", 400);
        Ok(())
    }
    fn editing(&self) -> bool {
        self.windows
            .get("approval")
            .is_some_and(|w| w.visible && (w.over_editor() || w.editor.focused()))
    }
    fn hover(&mut self, id: &str, inside: bool) -> Result<()> {
        if inside {
            self.hovering.insert(id.to_owned());
            self.timers.remove("leave");
            self.timers.remove("dock");
            if id == "approval" {
                self.timers.remove("leaveDetail");
            }
            self.docked = false;
            self.orb()?;
            if !self.bubble && !self.menu {
                self.after("enter", 150);
            }
        } else {
            self.hovering.remove(id);
            if id == "approval" {
                self.after("leaveDetail", 350);
            }
            if self.hovering.is_empty() {
                self.timers.remove("enter");
                if self.bubble && !self.timers.contains_key("auto") {
                    self.after("leave", 350);
                }
                self.after("dock", 400);
            }
        }
        Ok(())
    }
    fn menu(&mut self) -> Result<()> {
        self.close()?;
        self.menu = true;
        self.docked = false;
        self.orb()?;
        let (x, y) = ui::cursor()?;
        let a = ui::area(Some((x, y)))?;
        let online = matches!(
            backend::status()["status"].as_str(),
            Some("running" | "starting")
        );
        let h = if online { 178 } else { 142 };
        let w = self.ensure("menu")?;
        let x = if x + a.px(212) > a.x + a.w {
            x - a.px(212)
        } else {
            x + a.px(4)
        };
        let y = if y + a.px(h + 4) > a.y + a.h {
            y - a.px(h + 4)
        } else {
            y + a.px(4)
        };
        w.place(a, a.clamp(x, y, 208, h), 208, h);
        w.state(json!({"online":online}));
        w.reveal()
    }
    fn move_orb(&mut self) -> Result<()> {
        let Some(mut drag) = self.drag.take() else {
            return Ok(());
        };
        let p = ui::cursor()?;
        let delta = (p.0 - drag.last.0, p.1 - drag.last.1);
        if delta != (0, 0)
            && (drag.moved || p.0.abs_diff(drag.start.0) + p.1.abs_diff(drag.start.1) > 4)
        {
            drag.moved = true;
            drag.last = p;
            let a = ui::area(Some(p))?;
            let (x, y) = self.origin()?;
            let s = self.size();
            self.ensure("overlay")?
                .place(a, a.clamp(x + delta.0, y + delta.1, s, s), s, s);
        }
        self.drag = Some(drag);
        Ok(())
    }
    fn release(&mut self) -> Result<()> {
        self.move_orb()?;
        let Some(drag) = self.drag.take() else {
            return Ok(());
        };
        if !drag.moved {
            background(self.app.clone(), "open".into(), self.cfg.clone());
            return self.close();
        }
        let (x, y) = self.origin()?;
        let a = ui::area(Some((x, y)))?;
        if self.snap() {
            let side = self.side(a, x);
            self.save(json!({"side":side,"anchorY":a.to_logical((x,y)).1,"pos":null}))?;
            self.docked = true;
            let end = if side == "left" {
                a.x
            } else {
                a.x + a.w - a.px(self.size())
            };
            self.slide = Some((Instant::now(), x, end));
            self.after("slide", 0);
        } else {
            let (x, y) = a.to_logical((x, y));
            self.save(json!({"pos":{"x":x,"y":y}}))?;
        }
        self.orb()
    }
    fn timeout(&mut self, key: &'static str) -> Result<()> {
        match key {
            "tick" => {
                self.after("tick", 1000);
                self.refresh()?;
                if self.progress["state"] == "busy" && self.progress["title"] != "检查更新" {
                    self.progress["detail"] = json!(backend::last_line());
                    let state = self.progress.clone();
                    self.ensure("progress")?.state(state);
                }
            }
            "top" => {
                self.after("top", 400);
                if self.enabled() {
                    for id in ["overlay", "bubble", "approval", "menu"] {
                        if let Some(w) = self.windows.get(id).filter(|w| w.visible) {
                            w.top();
                        }
                    }
                }
            }
            "slide" => {
                if let Some((start, x, end)) = self.slide {
                    let t = (start.elapsed().as_secs_f64() / 0.22).min(1.0) - 1.0;
                    let next = end
                        + ((end - x) as f64 * (2.70158 * t.powi(3) + 1.70158 * t * t)).round()
                            as i32;
                    let y = self.origin()?.1;
                    let s = self.size();
                    self.ensure("overlay")?
                        .place(ui::area(Some((next, y)))?, (next, y), s, s);
                    if t < 0.0 {
                        self.after("slide", 16);
                    } else {
                        self.slide = None;
                    }
                }
            }
            "enter" if !self.hovering.is_empty() => self.show(false)?,
            "leave" | "auto" if self.hovering.is_empty() => {
                if self.editing() {
                    self.after("leave", 350)
                } else {
                    self.close()?
                }
            }
            "dock"
                if self.hovering.is_empty()
                    && !self.bubble
                    && !self.menu
                    && self.drag.is_none() =>
            {
                self.docked = true;
                self.orb()?;
            }
            "detail" if self.bubble && self.hovering.contains("bubble") => {
                self.detail = self.pending.take();
                self.timers.remove("hideDetail");
                self.render()?;
            }
            "leaveDetail" if !self.hovering.contains("approval") => {
                if self.editing() {
                    self.after("leaveDetail", 350)
                } else {
                    self.close_detail()?
                }
            }
            "hideBubble" if !self.bubble => self.hide("bubble")?,
            "hideDetail" if self.detail.is_none() => self.hide("approval")?,
            "showProgress" if !self.progress.is_null() => {
                self.ensure("progress")?;
                let state = self.progress.clone();
                self.ensure("progress")?.state(state);
                self.ensure("progress")?.reveal()?;
            }
            "hideProgress" => {
                self.progress = Value::Null;
                self.hide("progress")?;
            }
            "bubble" | "approval" | "menu" | "progress" | "settings" => {
                if self.windows.get(key).is_some_and(|w| !w.visible) {
                    self.windows.remove(key);
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn settings_page(&mut self, page: &str) -> Result<()> {
        let browsers: Vec<_> = crate::browser::installed()
            .into_iter()
            .map(|b| json!({"id": b.id,"label":b.label}))
            .collect();
        let panel = self.ensure("settings")?;
        panel.state(json!({"page":page,"browsers":browsers}));
        panel.reveal()
    }
    fn action(&mut self, id: &str) -> Result<()> {
        match id {
            "quit" => self.quit = true,
            "layout" => self.apply()?,
            "settings" => self.settings_page("general")?,
            "reset" => {
                self.close()?;
                self.docked = true;
                self.settings(json!({"pos":null,"anchorY":null,"side":"right"}))?;
            }
            "toggle" => self.settings(json!({"enabled":!self.enabled()}))?,
            "refresh" => {}
            "launch" if !self.launch.begin(Instant::now()) => {}
            "launch" | "promptShortcut" | "shortcut" | "removeShortcut" | "open" | "repo"
            | "start" | "stop" | "restart" | "detect" | "folder" | "update" => {
                background(self.app.clone(), id.to_owned(), self.cfg.clone())
            }
            _ => {}
        }
        Ok(())
    }
    fn act(&mut self, data: Value) -> Result<()> {
        let Some(id) = data["id"].as_str() else {
            return Ok(());
        };
        if self.detail.as_deref() != Some(id) {
            return Ok(());
        }
        match data["action"].as_str() {
            Some("detail") => {
                self.close()?;
                self.action("open")?;
            }
            Some("want-input") => {
                let w = self.ensure("approval")?;
                w.editor.focus();
            }
            _ => {
                if let Some(frame) = decision(&self.full, &data) {
                    deliver(self.cfg.clone(), frame);
                }
            }
        }
        Ok(())
    }
    fn event(
        &mut self,
        Event {
            source,
            action,
            value: v,
        }: Event,
    ) -> Result<()> {
        let id = source.as_str();

        match (id, action.as_str()) {
            ("tray", a) => self.action(a)?,
            ("worker", "launchFinished") => self.launch.finish(Instant::now()),
            ("worker", "prompted") => {
                self.cfg["shortcutPrompted"] = json!(true);
                config::save(&self.cfg)?;
            }
            ("worker", "folder") => {
                self.cfg["backendPath"] = v;
                config::save(&self.cfg)?;
            }
            ("worker", "progress") => {
                self.timers.remove("showProgress");
                self.progress = v;
                if self.progress.is_null() {
                    self.after("hideProgress", 0);
                } else {
                    let busy = self.progress["state"] == "busy";
                    self.after("showProgress", if busy { 700 } else { 0 });
                    self.after("hideProgress", if busy { 20000 } else { 3000 });
                }
            }
            ("overlay", "cancel") => {
                self.drag = None;
                self.apply()?;
            }
            ("approval", "redraw") => self.render()?,
            ("approval", "close") => self.close_detail()?,
            ("overlay" | "bubble" | "approval", "hover") => self.hover(id, v == true)?,
            ("overlay", "down") => {
                let p = ui::cursor()?;
                self.slide = None;
                self.drag = Some(Drag {
                    start: p,
                    last: p,
                    moved: false,
                });
                self.close()?;
                self.docked = false;
                self.orb()?;
            }
            ("overlay", "move") => self.move_orb()?,
            ("overlay", "up") => self.release()?,
            ("overlay", "context") => self.menu()?,
            ("menu", "close" | "action") => {
                self.menu = false;
                self.hide("menu")?;
                self.after("dock", 400);
                if let Some(a @ ("open" | "settings" | "start" | "stop" | "restart")) = v.as_str() {
                    self.action(a)?;
                }
            }
            ("settings", "page") => {
                if let Some(page @ ("general" | "launch")) = v.as_str() {
                    self.settings_page(page)?;
                }
            }
            ("settings", "set") if v.is_object() => self.settings(v)?,
            ("settings", "reset") => self.action("reset")?,

            ("settings", "close") => self.hide("settings")?,
            ("progress", "close") => self.hide("progress")?,
            ("bubble", "row") => {
                if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                    self.display.read(Some(s));
                    self.close()?;
                    self.refresh()?;
                    deliver(self.cfg.clone(), json!({"type":"goto","sessionId":s}));
                }
            }
            ("bubble", "readAll") => {
                self.display.read(None);
                self.refresh()?;
            }
            ("bubble", "close") => self.close()?,
            ("bubble", "detail") => {
                self.pending = v.as_str().map(str::to_owned);
                if self.pending.is_some() {
                    self.timers.remove("leaveDetail");
                    if self.pending != self.detail {
                        self.after("detail", 150);
                    }
                } else {
                    self.timers.remove("detail");
                    self.after("leaveDetail", 350);
                }
            }

            ("approval", "act") => self.act(v)?,
            _ => {}
        }
        Ok(())
    }
}

fn decision(full: &Value, data: &Value) -> Option<Value> {
    let id = data["id"].as_str()?;
    let row = full["rows"].as_array()?.iter().find(|r| r["id"] == id)?;
    match data["action"].as_str()? {
        action @ ("allow" | "reject") if row["ap"].is_object() => {
            Some(json!({"type":"approve","decision":action,"sessionId":id}))
        }
        "answer" if row["q"]["uiOnly"] == false && !data["answers"].as_array()?.is_empty() => {
            Some(json!({"type":"answer","sessionId":id,"answers":data["answers"]}))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_stale_or_incompatible_card_actions() {
        let full = json!({"rows":[{"id":"a","ap":{}},{"id":"q","q":{"uiOnly":false}}]});
        let allow = |id: &str| decision(&full, &json!({"id":id,"action":"allow"}));
        assert_eq!(
            allow("a"),
            Some(json!({"type":"approve","decision":"allow","sessionId":"a"}))
        );
        assert_eq!(allow("gone"), None);
        assert_eq!(allow("q"), None);
        assert_eq!(
            decision(&full, &json!({"id":"q","action":"answer","answers":[]})),
            None
        );
    }
}
