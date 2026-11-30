//! Monitor geometry and panel placement (pure, platform-neutral).
//!
//! The windowing layer reports monitor origins and the global cursor in
//! physical pixels, but what "physical" means differs by platform:
//! - macOS: the desktop is laid out in points. A monitor origin is its point
//!   origin times that monitor's scale; the cursor is its point position times
//!   the primary monitor's scale.
//! - Windows (per-monitor DPI aware): the desktop is laid out in physical
//!   pixels directly.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorFrame {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

/// The global coordinate space the desktop is laid out in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DesktopSpace {
    /// Points; the cursor is reported scaled by the primary monitor's factor.
    Points { primary_scale: f64 },
    /// Physical pixels.
    Pixels,
}

/// A rectangle in desktop units, plus how many desktop units make one
/// logical (CSS) pixel on that monitor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesktopRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub units_per_css: f64,
}

impl DesktopSpace {
    pub fn current(primary_scale: f64) -> Self {
        if cfg!(target_os = "macos") {
            Self::Points {
                primary_scale: sanitize_scale(primary_scale),
            }
        } else {
            Self::Pixels
        }
    }

    pub fn rect(self, frame: &MonitorFrame) -> DesktopRect {
        let scale = sanitize_scale(frame.scale);
        match self {
            Self::Points { .. } => DesktopRect {
                x: f64::from(frame.x) / scale,
                y: f64::from(frame.y) / scale,
                width: f64::from(frame.width) / scale,
                height: f64::from(frame.height) / scale,
                units_per_css: 1.0,
            },
            Self::Pixels => DesktopRect {
                x: f64::from(frame.x),
                y: f64::from(frame.y),
                width: f64::from(frame.width),
                height: f64::from(frame.height),
                units_per_css: scale,
            },
        }
    }

    pub fn cursor(self, physical_x: f64, physical_y: f64) -> (f64, f64) {
        match self {
            Self::Points { primary_scale } => {
                (physical_x / primary_scale, physical_y / primary_scale)
            }
            Self::Pixels => (physical_x, physical_y),
        }
    }
}

impl DesktopRect {
    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    /// Where a window of `width` x `height` logical pixels goes so that it is
    /// centred on this monitor, kept inside it when the monitor is smaller.
    pub fn centered(&self, width: f64, height: f64) -> DesktopRect {
        let width = width * self.units_per_css;
        let height = height * self.units_per_css;
        let x = self.x + ((self.width - width) / 2.0).max(0.0);
        let y = self.y + ((self.height - height) / 2.0).max(0.0);
        DesktopRect {
            x: x.round(),
            y: y.round(),
            width: width.round(),
            height: height.round(),
            units_per_css: self.units_per_css,
        }
    }
}

/// Index of the monitor under `cursor` (desktop units), else the first one.
pub fn monitor_under(rects: &[DesktopRect], cursor: Option<(f64, f64)>) -> Option<usize> {
    if rects.is_empty() {
        return None;
    }
    let found = cursor.and_then(|point| rects.iter().position(|rect| rect.contains(point)));
    Some(found.unwrap_or(0))
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETINA: MonitorFrame = MonitorFrame {
        x: 0,
        y: 0,
        width: 3024,
        height: 1964,
        scale: 2.0,
    };
    // A 1x external display to the right of the 1512pt-wide Retina display.
    const EXTERNAL: MonitorFrame = MonitorFrame {
        x: 1512,
        y: 0,
        width: 1920,
        height: 1080,
        scale: 1.0,
    };

    #[test]
    fn points_space_finds_the_monitor_under_the_cursor() {
        let space = DesktopSpace::Points { primary_scale: 2.0 };
        let rects = [space.rect(&RETINA), space.rect(&EXTERNAL)];
        assert_eq!(
            monitor_under(&rects, Some(space.cursor(2000.0, 600.0))),
            Some(0)
        );
        assert_eq!(
            monitor_under(&rects, Some(space.cursor(3200.0, 100.0))),
            Some(1)
        );
    }

    #[test]
    fn falls_back_to_the_first_monitor() {
        let space = DesktopSpace::Pixels;
        let rects = [space.rect(&RETINA)];
        assert_eq!(monitor_under(&rects, None), Some(0));
        assert_eq!(monitor_under(&rects, Some((-50.0, -50.0))), Some(0));
        assert_eq!(monitor_under(&[], Some((0.0, 0.0))), None);
    }

    #[test]
    fn centres_in_points_on_macos() {
        let space = DesktopSpace::Points { primary_scale: 2.0 };
        let placed = space.rect(&EXTERNAL).centered(680.0, 440.0);
        assert_eq!((placed.x, placed.y), (1512.0 + 620.0, 320.0));
        assert_eq!((placed.width, placed.height), (680.0, 440.0));
        let placed = space.rect(&RETINA).centered(680.0, 440.0);
        assert_eq!((placed.x, placed.y), (416.0, 271.0));
    }

    #[test]
    fn centres_in_physical_pixels_on_windows() {
        let frame = MonitorFrame {
            x: -2560,
            y: 0,
            width: 2560,
            height: 1440,
            scale: 1.5,
        };
        let placed = DesktopSpace::Pixels.rect(&frame).centered(680.0, 440.0);
        assert_eq!((placed.width, placed.height), (1020.0, 660.0));
        assert_eq!((placed.x, placed.y), (-2560.0 + 770.0, 390.0));
    }

    #[test]
    fn stays_on_a_monitor_smaller_than_the_panel() {
        let tiny = MonitorFrame {
            x: 100,
            y: 50,
            width: 600,
            height: 400,
            scale: 1.0,
        };
        let placed = DesktopSpace::Pixels.rect(&tiny).centered(680.0, 440.0);
        assert_eq!((placed.x, placed.y), (100.0, 50.0));
    }

    #[test]
    fn ignores_a_broken_scale() {
        let broken = MonitorFrame {
            scale: f64::NAN,
            ..EXTERNAL
        };
        let rect = DesktopSpace::Pixels.rect(&broken);
        assert_eq!(rect.units_per_css, 1.0);
    }
}
