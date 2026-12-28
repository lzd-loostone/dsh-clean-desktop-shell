// Window origins are physical; UI sizes and offsets are logical pixels.
#[derive(Clone, Copy)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
}
impl Area {
    pub fn px(self, dip: i32) -> i32 {
        (dip as f64 * self.scale).round() as i32
    }
    // Electron stores DIP offsets relative to each monitor origin.
    pub fn to_physical(self, (x, y): (i32, i32)) -> (i32, i32) {
        (
            self.x.saturating_add(self.px(x.saturating_sub(self.x))),
            self.y.saturating_add(self.px(y.saturating_sub(self.y))),
        )
    }
    pub fn to_logical(self, (x, y): (i32, i32)) -> (i32, i32) {
        (
            self.x + ((x - self.x) as f64 / self.scale).round() as i32,
            self.y + ((y - self.y) as f64 / self.scale).round() as i32,
        )
    }
    pub fn clamp(self, x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
        (
            x.clamp(self.x, self.x + (self.w - self.px(w)).max(0)),
            y.clamp(self.y, self.y + (self.h - self.px(h)).max(0)),
        )
    }
    pub fn bubble(
        self,
        (x, y): (i32, i32),
        s: i32,
        h: i32,
        dock: Option<&str>,
    ) -> (i32, i32, &'static str) {
        let right = dock.map_or(x + self.px(s + 318) <= self.x + self.w, |side| {
            side == "left"
        });
        let (x, y) = self.clamp(
            x + self.px(if right { s - 12 } else { -300 }),
            y - self.px(2),
            312,
            h,
        );
        (x, y, if right { "right" } else { "left" })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_dpi_work_area_and_small_screens() {
        let area = Area {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1080,
            scale: 1.5,
        };
        assert_eq!(area.clamp(55, -100, 72, 72), (-108, 0));
        assert_eq!(area.to_physical((-1800, 120)), (-1740, 180));
        assert_eq!(area.to_logical((-1740, 180)), (-1800, 120));
        assert_eq!(area.clamp(-3000, 2000, 72, 72), (-1920, 972));
        assert_eq!(area.clamp(0, 0, 1600, 900), (-1920, 0));
        assert_eq!(area.bubble((-108, 972), 72, 200, None), (-558, 780, "left"));
        assert_eq!(
            area.bubble((-1920, 0), 72, 200, Some("left")),
            (-1830, 0, "right")
        );
    }
}
