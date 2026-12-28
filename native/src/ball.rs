use crate::{
    canvas::Canvas,
    ui::{Hit, Rect, View},
};
use serde_json::Value;

fn attention(a: &Value) -> Option<u32> {
    if a["approval"] == true {
        Some(0xfffbbf24)
    } else if a["question"] == true {
        Some(0xfff472b6)
    } else if a["unread"] == true {
        Some(0xffe2e8f0)
    } else {
        None
    }
}

fn ring_color(t: f32) -> u32 {
    let stops = [
        (0.48, [96.0, 165.0, 250.0, 0.0]),
        (0.74, [96.0, 165.0, 250.0, 242.0]),
        (0.86, [167.0, 139.0, 250.0, 242.0]),
        (0.94, [52.0, 211.0, 153.0, 217.0]),
        (1.0, [96.0, 165.0, 250.0, 0.0]),
    ];
    if t <= stops[0].0 || t >= 1.0 {
        return 0;
    }
    for pair in stops.windows(2) {
        if t <= pair[1].0 {
            let f = (t - pair[0].0) / (pair[1].0 - pair[0].0);
            let channel =
                |i: usize| (pair[0].1[i] + (pair[1].1[i] - pair[0].1[i]) * f).round() as u32;
            return (channel(3) << 24) | (channel(0) << 16) | (channel(1) << 8) | channel(2);
        }
    }
    0
}

// One rotation at 30 fps; offline uses the same angles at a slower rate.
pub fn ring_frame(mode: &str, seconds: f32) -> Option<(u8, f32)> {
    let period = match mode {
        "active" => 1.5,
        "offline" | "missing" => 6.,
        _ => return None,
    };
    let frame = (seconds % period * 45. / period) as u8 % 45;
    Some((frame, frame as f32 * 8.))
}

pub fn draw(c: &mut Canvas, v: &View) -> Vec<Hit> {
    let size = v.cfg["orbSize"].as_i64().unwrap_or(56).clamp(40, 96) as i32;
    let light = v.cfg["theme"] == "light";
    let alpha = v.cfg["opacity"].as_f64().unwrap_or(0.86).clamp(0.2, 1.0);
    let breathing = v.state["breathing"] == true;
    let breath = if breathing {
        0.91 - 0.09 * (v.phase * std::f32::consts::TAU / 3.2).cos()
    } else {
        1.0
    };
    let a = ((alpha as f32 * breath * 255.0).round() as u32).min(255) << 24;
    let dx = (v.shift * c.width as f32).round() as i32;
    let x = (c.width - size) / 2 + dx;
    let y = (c.height - size) / 2;
    let r = Rect::new(x, y, size, size);
    c.gradient(
        r,
        size / 2,
        a | if light { 0x00ffffff } else { 0x001e2432 },
        a | if light { 0x00e8ecf3 } else { 0x000e1118 },
    );
    c.stroke(
        r,
        size / 2,
        1.0,
        if light { 0x1f000000 } else { 0x29ffffff },
    );
    let mode = v.state["mode"].as_str().unwrap_or("idle");
    if let Some((_, angle)) = ring_frame(mode, v.phase) {
        let ring = Rect::new(x - 3, y - 3, size + 6, size + 6);
        for step in 0..52 {
            let t = 0.48 + (step as f32 + 0.5) * 0.01;
            let color = if mode == "active" {
                ring_color(t)
            } else {
                let alpha = ((t - 0.60) / 0.25).min((1. - t) / 0.15).max(0.) * 89.;
                ((alpha as u32) << 24) | 0x94a3b8
            };
            c.arc(
                ring,
                angle + (0.48 + step as f32 * 0.01) * 360.0,
                3.65,
                3.0,
                color,
            );
        }
    }
    let whale = (size as f32 * 0.6).round() as i32;
    let whale_rect = Rect::new(x + (size - whale) / 2, y + (size - whale) / 2, whale, whale);
    if mode == "offline" || mode == "missing" {
        c.whale_faded(whale_rect, !light);
    } else {
        c.whale(whale_rect, !light);
    }
    let right_edge =
        v.state["edgeSnap"] == true && v.state["docked"] == true && v.state["side"] == "right";
    let badge = &v.state["badge"];
    if badge["visible"] == true {
        let b = Rect::new(
            if right_edge { x - 4 } else { x + size - 14 },
            y - 4,
            18,
            18,
        );
        let is_attention = badge["tone"] == "attention";
        c.round(b, 9, if is_attention { 0xfffbbf24 } else { 0xff2563eb });
        c.stroke(b, 9, 1.5, 0x8c0a0c12);
        c.text(
            b,
            badge["label"].as_str().unwrap_or("0"),
            11,
            true,
            if is_attention { 0xff1f2937 } else { 0xffffffff },
            true,
        );
    }
    if let Some(color) = attention(&v.state["attention"]) {
        let d = Rect::new(
            if right_edge { x } else { x + size - 12 },
            y + size - 12,
            12,
            12,
        );
        c.round(d, 6, color);
        c.stroke(d, 6, 2.0, if light { 0xccffffff } else { 0x990a0c12 });
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_frames_repeat_after_one_revolution() {
        assert_eq!(ring_frame("active", 0.), Some((0, 0.)));
        assert_eq!(ring_frame("active", 1.5), ring_frame("active", 0.));
        assert_eq!(ring_frame("offline", 3.), Some((22, 176.)));
        assert_eq!(ring_frame("missing", 6.), Some((0, 0.)));
        assert_eq!(ring_frame("idle", 0.), None);
    }
    #[test]
    fn attention_priority_matches_overlay() {
        assert_eq!(
            attention(&serde_json::json!({"approval":true,"question":true,"unread":true})),
            Some(0xfffbbf24)
        );
        assert_eq!(
            attention(&serde_json::json!({"question":true,"unread":true})),
            Some(0xfff472b6)
        );
        assert_eq!(
            attention(&serde_json::json!({"unread":true})),
            Some(0xffe2e8f0)
        );
        assert_eq!(attention(&serde_json::json!({})), None);
    }
    #[test]
    fn ring_gradient_fades_at_both_ends() {
        assert_eq!(ring_color(0.48) >> 24, 0);
        assert!(ring_color(0.74) >> 24 > 230);
        assert_eq!(ring_color(1.0) >> 24, 0);
    }
}
