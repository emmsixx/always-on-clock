use crate::settings::{Position, Settings, Size};

pub const BAR_HEIGHT: f32 = 54.;
pub const DEFAULT_WIDTH: f32 = 260.;
pub const DEFAULT_HEIGHT: f32 = 128.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub origin: Position,
    pub size: Size,
}

impl Rect {
    // Work in physical coordinates until handing a rectangle to GPUI. This
    // also covers screens to the left of or above the primary monitor.
    pub fn fit(self, mut rect: Rect) -> Rect {
        rect.size.width = rect.size.width.clamp(1, self.size.width);
        rect.size.height = rect.size.height.clamp(1, self.size.height);
        rect.origin.x = rect.origin.x.clamp(
            self.origin.x,
            self.origin.x + self.size.width - rect.size.width,
        );
        rect.origin.y = rect.origin.y.clamp(
            self.origin.y,
            self.origin.y + self.size.height - rect.size.height,
        );
        rect
    }

    pub fn clock(self, settings: &Settings, face: Size, scale: f32) -> Rect {
        let min_width =
            ((DEFAULT_WIDTH * scale).ceil() as i32).max(face.width + (16. * scale) as i32);
        let min_height = ((DEFAULT_HEIGHT * scale).ceil() as i32)
            .max(face.height + ((BAR_HEIGHT + 8.) * scale) as i32);
        let mut size = settings.window_size.unwrap_or(Size {
            width: min_width,
            height: min_height,
        });
        size.width = size.width.max(min_width);
        size.height = size.height.max(min_height);
        let origin = settings.window_position.unwrap_or_else(|| Position {
            x: self.origin.x + (self.size.width - size.width) / 2,
            y: self.origin.y + (self.size.height - size.height) / 2,
        });
        self.fit(Rect { origin, size })
    }

    pub fn adjacent(self, clock: Rect, scale: f32) -> Rect {
        let width = (760. * scale).round() as i32;
        let height = (560. * scale).round() as i32;
        let gap = (16. * scale).round() as i32;
        let right = clock.origin.x + clock.size.width + gap;
        let left = clock.origin.x - width - gap;
        let right_room = self.origin.x + self.size.width - right;
        let left_room = clock.origin.x - gap - self.origin.x;
        let x = if right_room >= width || right_room >= left_room {
            right
        } else {
            left
        };
        self.fit(Rect {
            origin: Position {
                x,
                y: clock.origin.y,
            },
            size: Size { width, height },
        })
    }

    // Clamp only the visible pixels. Clamping a large saved window first
    // would shift the time when pinning near a screen edge.
    pub fn pinned_origin(self, clock: Rect, size: Size, scale: f32) -> Position {
        let origin = Position {
            x: clock
                .origin
                .x
                .saturating_add((clock.size.width - size.width) / 2),
            y: clock
                .origin
                .y
                .saturating_add((BAR_HEIGHT * scale).round() as i32),
        };
        self.fit(Rect { origin, size }).origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            origin: Position { x, y },
            size: Size { width, height },
        }
    }

    #[test]
    fn clamp_after_monitor_disconnect_and_oversized_restore() {
        let work = rect(0, 40, 1920, 1040);
        assert_eq!(work.fit(rect(-1800, -800, 300, 160)), rect(0, 40, 300, 160));
        assert_eq!(work.fit(rect(i32::MAX, 4000, i32::MAX, 5000)), work);
    }

    #[test]
    fn restore_fits_the_face_and_controls_after_a_size_change() {
        let work = rect(0, 0, 1920, 1080);
        let mut settings = Settings::default();
        assert_eq!(
            work.clock(
                &settings,
                Size {
                    width: 112,
                    height: 50
                },
                1.
            ),
            rect(830, 476, 260, 128)
        );
        settings.window_position = Some(Position { x: 1590, y: 923 });
        settings.window_size = Some(Size {
            width: 260,
            height: 128,
        });
        let face = Size {
            width: 444,
            height: 162,
        };
        let clock = work.clock(&settings, face, 1.5);
        assert_eq!(clock, rect(1452, 825, 468, 255));
        assert_eq!(
            work.pinned_origin(clock, face, 1.5),
            Position { x: 1464, y: 906 }
        );
    }

    #[test]
    fn settings_follow_the_clock_at_mixed_dpi() {
        let work = rect(-2560, -500, 2560, 1400);
        assert_eq!(
            work.adjacent(rect(-2400, 0, 400, 200), 1.5),
            rect(-1976, 0, 1140, 840)
        );
        assert_eq!(
            work.adjacent(rect(-450, 500, 400, 200), 1.5),
            rect(-1614, 60, 1140, 840)
        );
        assert_eq!(
            rect(0, 0, 700, 470).adjacent(rect(180, 28, 290, 140), 1.),
            rect(0, 0, 700, 470)
        );
        assert_eq!(
            rect(0, 0, 1200, 800).adjacent(rect(710, 90, 260, 140), 1.),
            rect(0, 90, 760, 560)
        );
    }

    #[test]
    fn pin_keeps_the_readout_in_place_and_recovers_offscreen_positions() {
        let work = rect(0, 40, 1920, 1040);
        let size = Size {
            width: 160,
            height: 60,
        };
        assert_eq!(
            work.pinned_origin(rect(1650, 800, 400, 500), size, 1.5),
            Position { x: 1760, y: 881 }
        );
        assert_eq!(
            work.pinned_origin(rect(-60, 800, 400, 500), size, 1.5),
            Position { x: 60, y: 881 }
        );
        assert_eq!(
            work.pinned_origin(rect(i32::MAX, i32::MAX, i32::MAX, 500), size, 1.),
            Position { x: 1760, y: 1020 }
        );
    }
}
