use crate::canvas::Canvas;
use crate::ui::{Hit, Rect, View};
use serde_json::{json, Value};

pub const SETTINGS_H: i32 = 502;

fn menu_items(online: bool) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut items = vec![("open", "↗", "在浏览器打开")];
    if online {
        items.extend([("restart", "↻", "重启后端"), ("stop", "", "关闭后端")]);
    } else {
        items.push(("start", "▶", "启动后端"));
    }
    items.push(("settings", "⚙", "悬浮窗设置"));
    items
}

fn slider_info(key: &str, value: f64) -> (String, f64) {
    let (n, lo, hi, unit) = match key {
        "opacity" => ((value * 100.0).round(), 20.0, 100.0, "%"),
        "orbSize" => (value, 40.0, 96.0, "px"),
        "fontSize" => (value, 11.0, 18.0, "px"),
        _ => ((value / 1000.0).round(), 2.0, 15.0, "s"),
    };
    (format!("{n}{unit}"), ((n - lo) / (hi - lo)).clamp(0.0, 1.0))
}

fn light(v: &View) -> bool {
    v.cfg["theme"].as_str() == Some("light")
}
fn colors(v: &View) -> (u32, u32, u32, u32, u32) {
    if light(v) {
        (0xfff9fafd, 0xff191e29, 0xff828892, 0xffe9ebef, 0xff2563eb)
    } else {
        (0xff151820, 0xfff1f3f8, 0xff858a95, 0xff252932, 0xff4f8cff)
    }
}
fn hit(r: Rect, action: &str, value: Value) -> Hit {
    Hit::new(r, action, value)
}

fn browser_choices(state: &Value) -> Vec<(&str, &str)> {
    let mut choices = vec![("system", "跟随系统默认浏览器")];
    if let Some(browsers) = state["browsers"].as_array() {
        for browser in browsers {
            if let (Some(id), Some(label)) = (browser["id"].as_str(), browser["label"].as_str()) {
                choices.push((id, label));
            }
        }
    }
    choices
}

fn selected_browser(cfg: &Value) -> &str {
    cfg["browser"].as_str().unwrap_or("system")
}

fn app_window(cfg: &Value) -> bool {
    cfg["appWindow"].as_bool().unwrap_or(true)
}

pub fn menu(c: &mut Canvas, v: &View) -> Vec<Hit> {
    let (bg, text, dim, field, accent) = colors(v);
    let bounds = Rect::new(0, 0, c.width, c.height);
    c.round(bounds, 10, bg);
    c.stroke(
        bounds,
        10,
        1.0,
        if light(v) { 0x33141821 } else { 0x33ffffff },
    );
    let mut hits = Vec::new();
    let mut y = 8;
    let items = menu_items(v.state["online"].as_bool().unwrap_or(false));
    for (index, (id, icon, label)) in items.iter().enumerate() {
        if index == 1 || *id == "settings" {
            c.round(Rect::new(16, y + 4, c.width - 32, 1), 0, field);
            y += 9;
        }
        let r = Rect::new(6, y, c.width - 12, 36);
        if v.over(r) {
            c.round(r, 7, field);
        }
        let ink = if v.over(r) { accent } else { dim };
        if *id == "stop" {
            c.arc(Rect::new(19, y + 13, 10, 10), -55., 290., 1.4, ink);
            c.round(Rect::new(23, y + 11, 2, 7), 1, ink);
        } else {
            c.text(Rect::new(16, y, 16, 36), icon, 13, false, ink, true);
        }
        c.text(
            Rect::new(42, y, c.width - 54, 36),
            label,
            v.cfg["fontSize"].as_i64().unwrap_or(13) as i32,
            false,
            text,
            false,
        );
        hits.push(hit(r, "action", json!(id)));
        y += 36;
    }
    hits
}

pub fn settings(c: &mut Canvas, v: &View) -> Vec<Hit> {
    let (bg, text, dim, field, accent) = colors(v);
    let panel = Rect::new(10, 10, c.width - 20, SETTINGS_H - 20);
    c.round(panel, 14, bg);
    c.stroke(
        panel,
        14,
        1.0,
        if light(v) { 0x33141821 } else { 0x30ffffff },
    );
    c.whale(Rect::new(24, 22, 16, 16), !light(v));
    c.text(
        Rect::new(48, 10, 220, 40),
        "悬浮球设置",
        13,
        true,
        dim,
        false,
    );
    let mut hits = vec![hit(
        Rect::new(10, 10, c.width - 20, 40),
        "drag",
        Value::Null,
    )];
    let close = Rect::new(c.width - 44, 17, 26, 26);
    if v.over(close) {
        c.round(close, 7, 0x44eb5050);
    }
    c.text(close, "✕", 13, false, dim, true);
    hits.push(hit(close, "close", Value::Null));
    let launch = v.state["page"].as_str() == Some("launch");
    for (i, (page, label)) in [("general", "常规"), ("launch", "启动浏览器")]
        .iter()
        .enumerate()
    {
        let r = Rect::new(28 + i as i32 * 130, 52, 124, 24);
        let selected = (*page == "launch") == launch;
        if selected {
            c.round(r, 6, field);
        }
        c.text(
            r,
            label,
            12,
            selected,
            if selected { accent } else { dim },
            true,
        );
        hits.push(hit(r, "page", json!(page)));
    }
    if launch {
        c.text(
            Rect::new(28, 86, 200, 20),
            "启动浏览器",
            13,
            true,
            text,
            false,
        );
        let choices = browser_choices(&v.state);
        let row_h = (256 / choices.len() as i32).min(32);
        for (i, (id, label)) in choices.iter().enumerate() {
            let r = Rect::new(28, 110 + i as i32 * row_h, c.width - 56, row_h);
            if v.over(r) {
                c.round(r, 6, field);
            }
            let selected = selected_browser(&v.cfg) == *id;
            let radio = Rect::new(r.x + 5, r.y + (row_h - 16) / 2, 16, 16);
            c.stroke(radio, 8, 1.5, if selected { accent } else { dim });
            if selected {
                c.round(Rect::new(radio.x + 4, radio.y + 4, 8, 8), 4, accent);
            }
            c.text(
                Rect::new(r.x + 29, r.y, r.w - 29, r.h),
                label,
                12,
                false,
                text,
                false,
            );
            hits.push(hit(r, "set", json!({"browser": id})));
        }
        let on = app_window(&v.cfg);
        let r = Rect::new(c.width - 68, 377, 40, 22);
        c.text(
            Rect::new(28, 372, c.width - 106, 32),
            "优先使用独立窗口",
            13,
            false,
            text,
            false,
        );
        if on {
            c.gradient(r, 11, accent, 0xff7c5cff);
        } else {
            c.round(r, 11, field);
        }
        c.round(
            Rect::new(r.x + if on { 21 } else { 3 }, r.y + 3, 16, 16),
            8,
            0xfff5f7fa,
        );
        hits.push(hit(r, "set", json!({"appWindow": !on})));
        let missing = !choices
            .iter()
            .any(|(id, _)| *id == selected_browser(&v.cfg));
        let hint = if missing {
            "原浏览器不可用，请重新选择"
        } else if on && selected_browser(&v.cfg) == "ego" {
            "请先在 ego lite 中安装 DSH 应用"
        } else if on {
            "未安装 DSH 应用时，尝试用独立窗口打开"
        } else {
            "使用普通浏览器标签页"
        };
        c.text(
            Rect::new(28, 401, c.width - 56, 18),
            hint,
            11,
            false,
            if missing { accent } else { dim },
            false,
        );
        let done = Rect::new(28, 428, c.width - 56, 32);
        c.gradient(done, 8, accent, 0xff7c5cff);
        c.text(done, "完成", 13, true, 0xffffffff, true);
        hits.push(hit(done, "close", Value::Null));
        c.text(
            Rect::new(28, 469, c.width - 56, 18),
            "拖动标题栏移动窗口 · 改动即时生效",
            11,
            false,
            dim,
            true,
        );
        return hits;
    }
    for (key, label, y) in [("enabled", "显示悬浮球", 78), ("edgeSnap", "自动贴边", 176)] {
        c.text(Rect::new(28, y, 160, 32), label, 13, false, text, false);
        let on = v.cfg[key].as_bool().unwrap_or(true);
        let r = Rect::new(c.width - 68, y + 5, 40, 22);
        if on {
            c.gradient(r, 11, accent, 0xff7c5cff);
        } else {
            c.round(r, 11, field);
        }
        c.round(
            Rect::new(r.x + if on { 21 } else { 3 }, r.y + 3, 16, 16),
            8,
            0xfff5f7fa,
        );
        hits.push(hit(r, "set", json!({(key): !on})));
    }
    c.text(Rect::new(28, 113, 110, 32), "主题", 13, false, text, false);
    let seg = Rect::new(c.width - 160, 116, 132, 26);
    c.round(seg, 8, field);
    for (i, (name, label)) in [("dark", "深色"), ("light", "浅色")].iter().enumerate() {
        let r = Rect::new(seg.x + 2 + i as i32 * 64, seg.y + 2, 64, 22);
        if (light(v) && *name == "light") || (!light(v) && *name == "dark") {
            c.round(r, 6, accent);
        }
        c.text(
            r,
            label,
            12,
            false,
            if (light(v) && *name == "light") || (!light(v) && *name == "dark") {
                0xffffffff
            } else {
                dim
            },
            true,
        );
        hits.push(hit(r, "set", json!({"theme": name})));
    }
    c.text(
        Rect::new(28, 152, 200, 18),
        "外观与行为",
        11,
        true,
        dim,
        false,
    );
    for (key, label, y, default) in [
        ("orbSize", "圆圈大小", 216, 56.0),
        ("opacity", "背景透明度", 266, 0.86),
        ("fontSize", "字号", 316, 13.0),
        ("bubbleTimeout", "气泡自动收起", 366, 5000.0),
    ] {
        let value = v.cfg[key].as_f64().unwrap_or(default);
        let (display, fraction) = slider_info(key, value);
        c.text(Rect::new(28, y, 170, 20), label, 13, false, text, false);
        c.text(
            Rect::new(c.width - 92, y, 64, 20),
            &display,
            12,
            true,
            accent,
            true,
        );
        let r = Rect::new(30, y + 24, c.width - 60, 18);
        let track = Rect::new(r.x, r.y + 7, r.w, 4);
        c.round(track, 2, field);
        c.round(
            Rect::new(track.x, track.y, (track.w as f64 * fraction) as i32, 4),
            2,
            accent,
        );
        c.round(
            Rect::new(r.x + ((r.w - 14) as f64 * fraction) as i32, r.y + 2, 14, 14),
            7,
            0xffffffff,
        );
        hits.push(hit(r, "slider", json!(key)));
    }
    let reset = Rect::new(28, 428, 140, 32);
    let done = Rect::new(176, 428, 140, 32);
    c.round(reset, 8, field);
    c.text(reset, "重置位置", 13, false, text, true);
    c.gradient(done, 8, accent, 0xff7c5cff);
    c.text(done, "完成", 13, true, 0xffffffff, true);
    hits.push(hit(reset, "reset", Value::Null));
    hits.push(hit(done, "close", Value::Null));
    c.text(
        Rect::new(28, 469, c.width - 56, 18),
        "拖动标题栏移动窗口 · 改动即时生效",
        11,
        false,
        dim,
        true,
    );
    hits
}

pub fn progress(c: &mut Canvas, v: &View) -> Vec<Hit> {
    c.round(Rect::new(0, 0, c.width, c.height), 0, 0xff10131a);
    let title = v.state["title"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("后端操作");
    let msg = v.state["message"].as_str().unwrap_or("请稍候…");
    let state = v.state["state"].as_str().unwrap_or("");
    let color = match state {
        "ok" => 0xff8fbfa4,
        "error" => 0xffe09090,
        _ => 0xff9aa3b2,
    };
    c.text(
        Rect::new(22, 18, c.width - 44, 20),
        title,
        14,
        true,
        0xffe8eaf0,
        false,
    );
    let dot = Rect::new(22, 50, 14, 14);
    match state {
        "ok" => c.stroke(dot, 7, 2.0, 0xff3d8b6a),
        "error" => c.stroke(dot, 7, 2.0, 0xffc0564d),
        _ => {
            c.stroke(dot, 7, 2.0, 0xff2c3644);
            c.arc(dot, v.phase * 450.0, 85.0, 2.0, 0xff7f858f);
        }
    }
    c.text(
        Rect::new(46, 48, c.width - 68, 20),
        msg,
        13,
        false,
        color,
        false,
    );
    if let Some(detail) = v.state["detail"].as_str().filter(|s| !s.is_empty()) {
        c.text(
            Rect::new(22, 80, c.width - 44, 18),
            detail,
            11,
            false,
            0xff6f7887,
            false,
        );
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_choices_include_system_and_installed_browsers() {
        let state = json!({"browsers": [{"id": "edge", "label": "Edge"}, {"id": "firefox", "label": "Firefox"}]});
        assert_eq!(
            browser_choices(&state),
            vec![
                ("system", "跟随系统默认浏览器"),
                ("edge", "Edge"),
                ("firefox", "Firefox")
            ]
        );
        assert_eq!(
            browser_choices(&json!({})),
            vec![("system", "跟随系统默认浏览器")]
        );
    }

    #[test]
    fn launch_settings_defaults_and_missing_browser_remain_recoverable() {
        let cfg = json!({});
        assert_eq!(selected_browser(&cfg), "system");
        assert!(app_window(&cfg));
        let cfg = json!({"browser": "uninstalled", "appWindow": false});
        assert_eq!(selected_browser(&cfg), "uninstalled");
        assert!(!app_window(&cfg));
        assert_eq!(browser_choices(&json!({}))[0].0, "system");
    }

    #[test]
    fn menu_changes_backend_actions_with_online_state() {
        assert_eq!(
            menu_items(true).iter().map(|x| x.0).collect::<Vec<_>>(),
            ["open", "restart", "stop", "settings"]
        );
        assert_eq!(
            menu_items(false).iter().map(|x| x.0).collect::<Vec<_>>(),
            ["open", "start", "settings"]
        );
    }

    #[test]
    fn slider_values_use_original_units_and_bounds() {
        let (label, fraction) = slider_info("opacity", 0.86);
        assert_eq!(label, "86%");
        assert!((fraction - 0.825).abs() < 1e-10);
        assert_eq!(
            slider_info("orbSize", 56.0),
            ("56px".to_string(), 16.0 / 56.0)
        );
        assert_eq!(
            slider_info("bubbleTimeout", 5000.0),
            ("5s".to_string(), 3.0 / 13.0)
        );
        assert_eq!(slider_info("fontSize", 50.0).1, 1.0);
    }
}
