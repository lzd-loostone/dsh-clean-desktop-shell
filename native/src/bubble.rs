use crate::{
    canvas::Canvas,
    ui::{Hit, Rect, View},
};
use serde_json::{json, Value};

pub fn row_center(index: usize) -> i32 {
    75 + index as i32 * 42
}

pub fn height(state: &Value) -> i32 {
    let n = state["rows"].as_array().map_or(0, |r| r.len()) as i32;
    let body = if n == 0 { 54 } else { n * 42 + 8 };
    let more = if state["more"].as_i64().unwrap_or(0) > 0 {
        26
    } else {
        0
    };
    20 + (43 + body + more + 2).clamp(96, 480)
}

fn title(state: &Value) -> String {
    match state["mode"].as_str().unwrap_or("offline") {
        "idle"
            if state["rows"]
                .as_array()
                .map_or(false, |rows| rows.iter().any(|r| r["kind"] == "running")) =>
        {
            "子 Agent 运行中".into()
        }
        "idle" => "DSH 空闲".into(),
        "active" => format!(
            "{} 个会话运行中",
            state["runningCount"].as_i64().unwrap_or(0)
        ),
        "missing" => "未接入状态源".into(),
        _ => "后端未连接".into(),
    }
}

fn flash(kind: &str, age: f32) -> Option<u32> {
    if !age.is_finite() || age < 0.0 || age >= 2.0 {
        return None;
    }
    let (rgb, peak) = match kind {
        "approval" => (0xfbbf24, 107.0),
        "question" => (0xf472b6, 107.0),
        "done" => (0xe2e8f0, 102.0),
        _ => return None,
    };
    let t = age % 1.0;
    let strength = if t <= 0.35 {
        t / 0.35
    } else {
        (1.0 - t) / 0.65
    };
    let alpha = (peak * strength).round() as u32;
    if alpha == 0 {
        None
    } else {
        Some((alpha << 24) | rgb)
    }
}

pub fn draw(c: &mut Canvas, v: &View) -> Vec<Hit> {
    let light = v.cfg["theme"] == "light";
    let alpha = (v.cfg["opacity"].as_f64().unwrap_or(0.86).clamp(0.2, 1.0) * 255.0).round() as u32;
    let fs = v.cfg["fontSize"].as_i64().unwrap_or(13).clamp(11, 18) as i32;
    let bg = (alpha << 24) | if light { 0x00f6f7fa } else { 0x0010131a };
    let fg = if light { 0xf2141821 } else { 0xf2ffffff };
    let dim = if light { 0x8c141821 } else { 0x8cffffff };
    let track = if light { 0x0d000000 } else { 0x0fffffff };
    let hover = if light { 0x0f000000 } else { 0x17ffffff };
    let card = Rect::new(10, 10, (c.width - 20).max(0), (c.height - 20).max(0));
    // Draw the diamond-shaped tail beneath the card so only its outer half remains visible.
    let right = v.state["bubbleSide"] == "left";
    let center_y = card.y
        + (v.state["orbSize"].as_i64().unwrap_or(56) as i32 / 2).clamp(8, (card.h - 8).max(8));
    for dy in -5_i32..=5 {
        let width = 6 - dy.abs();
        let x = if right {
            card.x + card.w - 1
        } else {
            card.x - width + 1
        };
        c.round(Rect::new(x, center_y + dy, width, 1), 0, bg);
    }
    c.round(card, 14, bg);
    c.stroke(card, 14, 1.0, if light { 0x1a000000 } else { 0x24ffffff });
    c.clip(card);
    let rows = v.state["rows"].as_array();
    let live_child = v.state["mode"] == "idle"
        && rows.map_or(false, |rs| rs.iter().any(|r| r["kind"] == "running"));
    let dot_color = if v.state["mode"] == "active" || live_child {
        0xff60a5fa
    } else if v.state["mode"] == "idle" {
        0xff34d399
    } else {
        0xff64748b
    };
    c.round(Rect::new(24, 27, 9, 9), 5, dot_color);
    c.text(
        Rect::new(41, 19, card.w - 90, 25),
        &title(&v.state),
        fs + 2,
        true,
        fg,
        false,
    );
    let mut hits = vec![Hit::new(card, "close", Value::Null)];
    if rows.map_or(false, |rs| rs.iter().any(|r| r["kind"] == "done")) {
        let r = Rect::new(card.x + card.w - 38, 21, 24, 22);
        c.round(r, 7, if v.over(r) { hover } else { track });
        c.text(r, "✓", fs, true, if v.over(r) { fg } else { dim }, true);
        hits.push(Hit::new(r, "readAll", Value::Null));
    }
    let count = rows.map_or(0, |r| r.len());
    if count == 0 {
        let msg = if v.state["mode"] == "missing" {
            "在 cordis 中启用桌面壳插件后显示"
        } else {
            "等待任务开始…"
        };
        c.text(
            Rect::new(26, 57, card.w - 32, 28),
            msg,
            fs - 1,
            false,
            dim,
            false,
        );
    }
    if let Some(rows) = rows {
        for (i, row) in rows.iter().enumerate() {
            let r = Rect::new(16, row_center(i) - 20, card.w - 12, 40);
            if v.over(r) {
                c.round(r, 9, hover);
            }
            let kind = row["kind"].as_str().unwrap_or("");
            if let Some(color) = row["id"]
                .as_str()
                .and_then(|id| v.flashes.get(id))
                .and_then(|age| flash(kind, *age))
            {
                c.round(r, 9, color);
            }
            let (label, color) = match kind {
                "running" => ("处理中", 0xff60a5fa),
                "approval" => ("需要审批", 0xfffbbf24),
                "question" => ("需要回答", 0xfff472b6),
                "done" => ("已完成", dim),
                _ => (kind, dim),
            };
            let bw = if kind == "approval" || kind == "question" {
                66
            } else {
                53
            };
            let badge = Rect::new(r.x + 10, r.y + 9, bw, 22);
            c.round(badge, 6, track);
            c.text(badge, label, fs - 2, true, color, true);
            c.text(
                Rect::new(badge.x + bw + 9, r.y, (r.w - bw - 66).max(0), 40),
                row["name"].as_str().unwrap_or(""),
                fs,
                false,
                if kind == "done" { dim } else { fg },
                false,
            );
            if row["ring"]["visible"] == true {
                let ring = Rect::new(r.x + r.w - 32, r.y + 9, 22, 22);
                let color = if row["ring"]["tone"] == "attention" {
                    0xfffbbf24
                } else {
                    0xff60a5fa
                };
                c.arc(ring, v.phase * 200.0 + 144.0, 190.0, 2.0, color);
                c.text(
                    ring,
                    row["ring"]["label"].as_str().unwrap_or("0"),
                    10,
                    true,
                    color,
                    true,
                );
            } else if kind == "done" {
                c.round(
                    Rect::new(r.x + r.w - 19, r.y + 16, 7, 7),
                    4,
                    if light { 0xff334155 } else { 0xffe2e8f0 },
                );
            }
            if let Some(id) = row["id"].as_str() {
                hits.push(Hit::new(r, "row", json!(id)));
            }
        }
    }
    let more = v.state["more"].as_i64().unwrap_or(0);
    if more > 0 {
        let y = 55 + count as i32 * 42 + 4;
        c.text(
            Rect::new(26, y, card.w - 32, 22),
            &format!("+ 还有 {more} 个会话…"),
            fs - 2,
            false,
            dim,
            false,
        );
    }
    c.reset_clip();
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn top_edge_keeps_rounded_corners_and_plain_background() {
        let mut canvas = Canvas::new(312, 116, 1.0).unwrap();
        draw(&mut canvas, &View::default());
        let pixels = canvas.pixels();
        let pixel = |x: usize, y: usize| &pixels[(y * 312 + x) * 4..][..4];
        assert_eq!(pixel(10, 10)[3], 0);
        assert_eq!(pixel(80, 12), pixel(80, 15));
        assert_eq!(pixel(230, 12), pixel(230, 15));
    }
    #[test]
    fn height_reserves_margin_and_more_row() {
        assert_eq!(height(&json!({"rows":[]})), 119);
        assert_eq!(height(&json!({"rows":[{}]})), 116);
        assert_eq!(height(&json!({"rows":[{},{}],"more":3})), 183);
    }
    #[test]
    fn header_reflects_child_activity_and_offline() {
        assert_eq!(
            title(&json!({"mode":"idle","rows":[{"kind":"running"}]})),
            "子 Agent 运行中"
        );
        assert_eq!(
            title(&json!({"mode":"active","runningCount":2})),
            "2 个会话运行中"
        );
        assert_eq!(title(&json!({"mode":"missing"})), "未接入状态源");
    }
    #[test]
    fn flash_has_two_cycles_and_kind_specific_color() {
        assert_eq!(flash("approval", 0.0), None);
        assert_eq!(flash("approval", 0.35), Some(0x6bfbbf24));
        assert_eq!(flash("question", 1.35), Some(0x6bf472b6));
        assert_eq!(flash("done", 2.0), None);
        assert_eq!(flash("running", 0.35), None);
    }
}
