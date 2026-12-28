use crate::{
    canvas::Canvas,
    ui::{Hit, Rect, View},
};
use serde_json::{json, Value};

fn page(state: &Value, index: usize) -> Option<&Value> {
    state["pages"].as_array()?.get(index)
}
fn value<'a>(v: &'a Value, key: &str, fallback: &'a str) -> &'a str {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}
fn lines(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in s.split('\n') {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push(String::new());
        } else {
            for c in chars.chunks(18) {
                out.push(c.iter().collect());
            }
        }
    }
    out
}
fn content_height(state: &Value, index: usize) -> i32 {
    let mut h = 136;
    if state["kind"] == "question" {
        if let Some(p) = page(state, index) {
            h += 24 + lines(value(p, "q", "")).len() as i32 * 19;
            if let Some(s) = p["detail"].as_str().filter(|s| !s.is_empty()) {
                h += lines(s).len() as i32 * 18 + 5;
            }
            if state["uiOnly"] == true {
                h += 40;
            } else if let Some(opts) = p["opts"].as_array().filter(|a| !a.is_empty()) {
                h += opts
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| 18 + lines(s).len() as i32 * 18)
                    .sum::<i32>();
            } else {
                h += 40;
            }
        }
    } else {
        h += 24
            + state["reason"]
                .as_str()
                .map(|s| (lines(s).len() as i32 * 18).min(72))
                .unwrap_or(0);
    }
    if state["more"].as_u64().unwrap_or(0) > 0 {
        h += 18;
    }
    h
}
pub fn height(v: &View) -> i32 {
    content_height(&v.state, v.form.page).clamp(150, 420)
}
pub fn max_scroll(v: &View) -> i32 {
    (content_height(&v.state, v.form.page) - height(v)).max(0)
}
fn free_y(v: &View) -> Option<i32> {
    if v.state["kind"] != "question" || v.state["uiOnly"] == true || v.form.settled.is_some() {
        return None;
    }
    let p = page(&v.state, v.form.page)?;
    if p["opts"].as_array().is_some_and(|a| !a.is_empty()) {
        return None;
    }
    let detail = p["detail"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| lines(s).len() as i32 * 18 + 5)
        .unwrap_or(0);
    Some(
        82 + lines(value(p, "q", "")).len() as i32 * 19 + detail - v.scroll.clamp(0, max_scroll(v)),
    )
}
pub fn input(v: &View) -> Option<(Rect, String)> {
    let y = free_y(v)?;
    if y < 48 || y + 28 > height(v) - 54 {
        return None;
    }
    Some((Rect::new(24, y, 272, 28), v.form.text().to_owned()))
}
fn button(
    c: &mut Canvas,
    v: &View,
    hits: &mut Vec<Hit>,
    r: Rect,
    caption: &str,
    action: &str,
    value: Value,
    color: u32,
) {
    c.round(r, 8, if v.over(r) { 0x40ffffff } else { 0x18ffffff });
    c.stroke(r, 8, 1.0, color);
    c.text(r, caption, 12, true, color, true);
    hits.push(Hit::new(r, action, value));
}
pub fn draw(c: &mut Canvas, v: &View) -> Vec<Hit> {
    let mut hits = Vec::new();
    let w = c.width;
    let h = c.height;
    let light = v.cfg["theme"] == "light";
    let fg = if light { 0xf2141821 } else { 0xf2ffffff };
    let dim = if light { 0x99141821 } else { 0x99ffffff };
    let border = if light { 0x33000000 } else { 0x38ffffff };
    let pink = if light { 0xffdb2777 } else { 0xfff472b6 };
    let amber = if light { 0xffd97706 } else { 0xfffbbf24 };
    let q = v.state["kind"] == "question";
    let card = Rect::new(10, 10, w - 20, h - 20);
    let bg = if light { 0xe6f6f7fa } else { 0xe610131a };
    let center = (v.state["tailY"].as_i64().unwrap_or(48) as i32).clamp(32, h - 32);
    for dy in -5_i32..=5 {
        let width = 6 - dy.abs();
        let x = if v.state["tail"] == "left" {
            card.x - width
        } else {
            card.x + card.w
        };
        c.round(Rect::new(x, center + dy, width, 1), 0, bg);
    }
    c.round(card, 14, bg);
    c.stroke(card, 14, 1.0, border);
    c.gradient(
        Rect::new(11, 11, w - 22, 3),
        2,
        if q { pink } else { amber },
        0xffa78bfa,
    );
    hits.push(Hit::new(card, "detail", Value::Null));
    let badge = if q {
        if page(&v.state, 0).is_some_and(|p| p["plan"] == true) {
            "计划评审"
        } else {
            "需要回答"
        }
    } else {
        "需要审批"
    };
    c.text(
        Rect::new(24, 20, 74, 24),
        badge,
        11,
        true,
        if q { pink } else { amber },
        false,
    );
    c.text(
        Rect::new(101, 20, w - 125, 24),
        value(&v.state, "name", "会话"),
        13,
        true,
        fg,
        false,
    );
    let bottom = h - 55;
    c.clip(Rect::new(24, 48, w - 48, (bottom - 48).max(0)));
    let mut y = 58 - v.scroll.clamp(0, max_scroll(v));
    if q {
        if let Some(p) = page(&v.state, v.form.page) {
            let total = v.state["pages"].as_array().map(Vec::len).unwrap_or(0);
            c.text(
                Rect::new(24, y, w - 150, 20),
                value(p, "header", ""),
                11,
                false,
                dim,
                false,
            );
            if total > 1 {
                let prev = Rect::new(w - 108, y, 20, 20);
                let next = Rect::new(w - 46, y, 20, 20);
                c.text(prev, "‹", 16, true, fg, true);
                c.text(next, "›", 16, true, fg, true);
                c.text(
                    Rect::new(w - 86, y, 38, 20),
                    &format!("{}/{}", v.form.page + 1, total),
                    11,
                    false,
                    dim,
                    true,
                );
                if y >= 48 && y + 20 <= bottom {
                    if v.form.page > 0 {
                        hits.push(Hit::new(prev, "prev", Value::Null));
                    }
                    if v.form.page + 1 < total {
                        hits.push(Hit::new(next, "next", Value::Null));
                    }
                }
            }
            y += 24;
            for line in lines(value(p, "q", "")) {
                c.text(Rect::new(24, y, w - 48, 19), &line, 13, true, fg, false);
                y += 19;
            }
            if let Some(s) = p["detail"].as_str().filter(|s| !s.is_empty()) {
                for line in lines(s) {
                    if y + 18 > 48 && y < bottom {
                        c.text(Rect::new(32, y, w - 56, 18), &line, 12, false, dim, false);
                    }
                    y += 18;
                }
                y += 5;
            }
            if v.state["uiOnly"] == true {
                c.text(
                    Rect::new(24, y, w - 48, 30),
                    "请在 DSH 界面完成作答",
                    12,
                    false,
                    dim,
                    false,
                );
                y += 40;
            } else if let Some(opts) = p["opts"].as_array().filter(|a| !a.is_empty()) {
                for opt in opts {
                    if let Some(s) = opt.as_str() {
                        let wrapped = lines(s);
                        let r = Rect::new(24, y, w - 48, 12 + wrapped.len() as i32 * 18);
                        c.round(
                            r,
                            8,
                            if v.form.selected(s) {
                                0x29f472b6
                            } else {
                                border
                            },
                        );
                        if v.form.selected(s) {
                            c.stroke(r, 8, 1.0, pink);
                        }
                        for (i, line) in wrapped.iter().enumerate() {
                            c.text(
                                Rect::new(32, y + 6 + i as i32 * 18, w - 64, 18),
                                line,
                                12,
                                false,
                                fg,
                                false,
                            );
                        }
                        let top = y.max(48);
                        let visible = (y + r.h).min(bottom) - top;
                        if visible > 0 && v.form.settled.is_none() {
                            hits.push(Hit::new(
                                Rect::new(r.x, top, r.w, visible),
                                "option",
                                json!(s),
                            ));
                        }
                        y += r.h + 6;
                    }
                }
            } else {
                y += 40;
            }
        }
    } else {
        c.text(Rect::new(24, y, 65, 20), "请求工具", 12, false, dim, false);
        c.text(
            Rect::new(90, y, w - 114, 20),
            value(&v.state, "toolName", "未知工具"),
            14,
            true,
            fg,
            false,
        );
        y += 24;
        if let Some(s) = v.state["reason"].as_str() {
            for line in lines(s).iter().take(4) {
                c.text(Rect::new(24, y, w - 48, 18), line, 12, false, fg, false);
                y += 18;
            }
        }
    }
    c.text(
        Rect::new(24, y, w - 48, 20),
        &format!("等待 {}", value(&v.state, "ageLabel", "…")),
        11,
        false,
        dim,
        false,
    );
    y += 20;
    if let Some(n) = v.state["more"].as_u64().filter(|n| *n > 0) {
        c.text(
            Rect::new(24, y, w - 48, 18),
            &format!("另有 {n} 项在排队"),
            11,
            false,
            dim,
            false,
        );
    }
    c.reset_clip();
    let by = h - 44;
    if let Some(done) = &v.form.settled {
        c.text(
            Rect::new(24, by, w - 48, 28),
            done,
            12,
            true,
            0xff34d399,
            false,
        );
    } else {
        button(
            c,
            v,
            &mut hits,
            Rect::new(24, by, 72, 30),
            "查看详情",
            "detail",
            Value::Null,
            dim,
        );
        if !q {
            button(
                c,
                v,
                &mut hits,
                Rect::new(w - 190, by, 55, 30),
                "拒绝",
                "reject",
                Value::Null,
                0xfff87171,
            );
            button(
                c,
                v,
                &mut hits,
                Rect::new(w - 128, by, 104, 30),
                "允许一次",
                "allow",
                Value::Null,
                0xff34d399,
            );
        } else {
            let p = page(&v.state, v.form.page);
            let quick = v.state["pages"].as_array().is_some_and(|a| a.len() == 1)
                && p.is_some_and(|p| {
                    p["opts"].as_array().is_some_and(|a| !a.is_empty()) && p["multi"] != true
                });
            if !quick && v.state["uiOnly"] != true {
                let r = Rect::new(w - 148, by, 124, 30);
                let total = v.state["pages"].as_array().map(Vec::len).unwrap_or(0);
                let caption = if total > 1 {
                    format!("提交（{}/{} 已答）", v.form.answered_count(), total)
                } else {
                    "提交".into()
                };
                if v.form.all_answered() {
                    button(c, v, &mut hits, r, &caption, "submit", Value::Null, pink);
                } else {
                    c.round(r, 8, border);
                    c.text(r, &caption, 12, true, dim, true);
                }
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn detail_tail_points_back_to_the_bubble() {
        for (side, x) in [("left", 6), ("right", 313)] {
            let mut v = View::default();
            v.state = json!({"tail":side,"tailY":72});
            let mut c = Canvas::new(320, height(&v), 1.).unwrap();
            draw(&mut c, &v);
            assert!(c.pixels()[(72 * 320 + x) * 4 + 3] > 0);
        }
    }
    #[test]
    fn long_options_and_details_reserve_their_full_height() {
        let mut view = View::default();
        view.state = json!({"kind":"question", "pages":[{"id":"p","q":"确认？","opts":["同意"]}]});
        let short = height(&view);
        view.state["pages"][0]["opts"][0] = json!("确认内容".repeat(18));
        assert!(height(&view) > short);
        view.state["pages"][0]["detail"] = json!("说明".repeat(180));
        assert!(max_scroll(&view) > 100);
    }
    #[test]
    fn height_is_bounded_and_long_options_scroll() {
        let short = content_height(
            &json!({"kind":"question","pages":[{"id":"a","q":"Q","opts":["yes"]}]}),
            0,
        );
        let long = content_height(
            &json!({"kind":"question","pages":[{"id":"a","q":"Q","opts":["1","2","3","4","5","6","7","8","9","10"]}]}),
            0,
        );
        assert!((150..=420).contains(&short.clamp(150, 420)));
        assert!(long > short);
        assert!(long > 420);
    }
}
