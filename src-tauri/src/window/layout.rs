//! Window frame calculation (pure, platform-neutral).
//!
//! Every rectangle here lives in one global space whose origin is the
//! top-left corner of the primary display, with y growing downwards:
//! - macOS: Accessibility (`AXPosition`) coordinates, in points. AppKit's
//!   screen frames have their origin at the bottom-left of the primary
//!   display and y growing upwards; `from_cocoa` converts them first.
//! - Windows: virtual-screen coordinates in physical pixels (ratelpaw is
//!   per-monitor DPI aware, so other apps' windows and the monitors' work
//!   areas are reported unscaled).
//!
//! A window's frame is what the user sees: on Windows the invisible resize
//! borders are added back only when the frame is applied (`outer_for`).

/// A rectangle in global coordinates (top-left origin, y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Finite, with a positive width and height.
    pub fn is_usable(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|value| value.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }

    /// Area shared with `other` (0 when they do not overlap).
    pub fn overlap_area(&self, other: &Rect) -> f64 {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if width > 0.0 && height > 0.0 {
            width * height
        } else {
            0.0
        }
    }

    /// Squared distance from `point` to the nearest point of this rectangle.
    fn distance_squared(&self, (x, y): (f64, f64)) -> f64 {
        let dx = (self.x - x).max(0.0).max(x - self.right());
        let dy = (self.y - y).max(0.0).max(y - self.bottom());
        dx * dx + dy * dy
    }

    /// Whether every edge is within `tolerance` of `other`'s.
    pub fn approx_eq(&self, other: &Rect, tolerance: f64) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }
}

/// One display, in global coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// The whole display.
    pub frame: Rect,
    /// Where windows go: without the menu bar and Dock (macOS
    /// `visibleFrame`) or the taskbar (Windows work area).
    pub visible: Rect,
    /// Device pixels per coordinate unit: the backing scale on macOS (2 on
    /// a Retina display), 1 on Windows where coordinates are pixels already.
    /// Edges are rounded to whole device pixels.
    pub pixels_per_unit: f64,
}

impl Display {
    fn is_usable(&self) -> bool {
        self.frame.is_usable() && self.visible.is_usable()
    }

    fn pixels_per_unit(&self) -> f64 {
        if self.pixels_per_unit.is_finite() && self.pixels_per_unit > 0.0 {
            self.pixels_per_unit
        } else {
            1.0
        }
    }

    fn snap(&self, value: f64) -> f64 {
        let scale = self.pixels_per_unit();
        (value * scale).round() / scale
    }
}

/// The window presets (`CONTRACT.md`, _Window management_).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WindowCommand {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    /// Fills the visible area; not the native full screen.
    Maximize,
    /// Keeps the size (shrunk to the visible area if larger).
    Center,
    /// Keeps the position and size relative to the visible area.
    NextDisplay,
    /// `NextDisplay` in the opposite direction.
    PreviousDisplay,
    TopLeftQuarter,
    TopRightQuarter,
    BottomLeftQuarter,
    BottomRightQuarter,
    /// The first of three columns, or of three rows on a display taller
    /// than it is wide; likewise for the other thirds.
    FirstThird,
    CenterThird,
    LastThird,
    FirstTwoThirds,
    LastTwoThirds,
}

impl WindowCommand {
    #[cfg(test)]
    pub const ALL: [Self; 17] = [
        Self::LeftHalf,
        Self::RightHalf,
        Self::TopHalf,
        Self::BottomHalf,
        Self::Maximize,
        Self::Center,
        Self::NextDisplay,
        Self::PreviousDisplay,
        Self::TopLeftQuarter,
        Self::TopRightQuarter,
        Self::BottomLeftQuarter,
        Self::BottomRightQuarter,
        Self::FirstThird,
        Self::CenterThird,
        Self::LastThird,
        Self::FirstTwoThirds,
        Self::LastTwoThirds,
    ];

    /// Whether a dialog may be arranged this way: moved, never resized.
    pub fn suits_dialogs(self) -> bool {
        matches!(
            self,
            Self::Center | Self::NextDisplay | Self::PreviousDisplay
        )
    }

    /// Whether the preset only makes sense for a window that can be resized.
    fn needs_resizing(self) -> bool {
        !matches!(
            self,
            Self::Center | Self::NextDisplay | Self::PreviousDisplay
        )
    }

    /// Whether pressing the preset's shortcut again changes its size
    /// (`Share`): the four halves.
    pub fn cycles(self) -> bool {
        matches!(
            self,
            Self::LeftHalf | Self::RightHalf | Self::TopHalf | Self::BottomHalf
        )
    }
}

const ONE_THIRD: f64 = 1.0 / 3.0;
const TWO_THIRDS: f64 = 2.0 / 3.0;

/// How much of the visible area a half preset takes. Pressing the same
/// half's shortcut again goes 1/2, 2/3, 1/3 and back to 1/2
/// (see `cycle`). Other presets ignore it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Share {
    #[default]
    Half,
    TwoThirds,
    OneThird,
}

impl Share {
    /// The size after this one when the shortcut is pressed again.
    pub fn next(self) -> Self {
        match self {
            Self::Half => Self::TwoThirds,
            Self::TwoThirds => Self::OneThird,
            Self::OneThird => Self::Half,
        }
    }

    /// The part of the area's length taken.
    fn size(self) -> f64 {
        match self {
            Self::Half => 0.5,
            Self::TwoThirds => TWO_THIRDS,
            Self::OneThird => ONE_THIRD,
        }
    }

    /// The part left over (`1 - size`), spelled with the same constants so
    /// a 1/3 and the 2/3 beside it split the area at the same edge.
    fn rest(self) -> f64 {
        match self {
            Self::Half => 0.5,
            Self::TwoThirds => ONE_THIRD,
            Self::OneThird => TWO_THIRDS,
        }
    }
}

/// Why a preset cannot be applied, before any native call is made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutError {
    NoDisplay,
    OnlyOneDisplay,
    NotResizable,
}

/// Where a window goes, and the visible area of the display it goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub frame: Rect,
    pub area: Rect,
}

/// Converts an AppKit screen rectangle (origin at the bottom-left of the
/// primary display, y up) to global top-left coordinates.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn from_cocoa(rect: Rect, primary_height: f64) -> Rect {
    Rect::new(
        rect.x,
        primary_height - (rect.y + rect.height),
        rect.width,
        rect.height,
    )
}

/// The display a window is on: the one it overlaps most, or the nearest one
/// when it overlaps none (a window dragged off screen). Displays without a
/// usable size are ignored.
pub fn display_of(window: &Rect, displays: &[Display]) -> Option<usize> {
    let usable = || {
        displays
            .iter()
            .enumerate()
            .filter(|(_, display)| display.is_usable())
    };
    let mut best: Option<(usize, f64)> = None;
    for (index, display) in usable() {
        let area = window.overlap_area(&display.frame);
        if area > 0.0 && best.is_none_or(|(_, most)| area > most) {
            best = Some((index, area));
        }
    }
    if let Some((index, _)) = best {
        return Some(index);
    }
    let center = window.center();
    let mut nearest: Option<(usize, f64)> = None;
    for (index, display) in usable() {
        let distance = display.frame.distance_squared(center);
        if nearest.is_none_or(|(_, closest)| distance < closest) {
            nearest = Some((index, distance));
        }
    }
    nearest.map(|(index, _)| index)
}

/// The display after `current`, left to right (top to bottom for displays
/// in a column), wrapping around; with `backwards`, the one before it in
/// the same order. `None` with fewer than two displays.
fn next_display(current: usize, displays: &[Display], backwards: bool) -> Option<usize> {
    let mut order: Vec<usize> = (0..displays.len())
        .filter(|&index| displays[index].is_usable())
        .collect();
    if order.len() < 2 {
        return None;
    }
    order.sort_by(|&a, &b| {
        let (a, b) = (&displays[a].frame, &displays[b].frame);
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    let position = order.iter().position(|&index| index == current)?;
    let step = if backwards { order.len() - 1 } else { 1 };
    Some(order[(position + step) % order.len()])
}

/// Moves `rect` into `area`, shrinking it to fit when `resizable`. A window
/// larger than the area is aligned to its top-left corner, so its title
/// bar stays reachable.
fn fit_inside(rect: Rect, area: &Rect, resizable: bool) -> Rect {
    let (width, height) = if resizable {
        (rect.width.min(area.width), rect.height.min(area.height))
    } else {
        (rect.width, rect.height)
    };
    let x = clamp_start(rect.x, width, area.x, area.right());
    let y = clamp_start(rect.y, height, area.y, area.bottom());
    Rect::new(x, y, width, height)
}

/// `start` moved so `start..start + length` lies in `low..high`, or `low`
/// when it cannot. Never panics: a NaN anywhere falls back to `low` (or to
/// the bound that is a number), unlike `f64::clamp`.
fn clamp_start(start: f64, length: f64, low: f64, high: f64) -> f64 {
    let latest = high - length;
    if !(latest > low && latest.is_finite()) {
        return low;
    }
    start.max(low).min(latest)
}

/// The span of `start..start + length` from the fraction `from` to `to`,
/// as `(start, length)`. Inner edges are rounded to whole device pixels and
/// outer ones stay on the area's, so neighbouring spans (a 1/3 and the 2/3
/// beside it) meet without a gap.
fn span(display: &Display, start: f64, length: f64, from: f64, to: f64) -> (f64, f64) {
    let edge = |fraction: f64| {
        if fraction <= 0.0 {
            start
        } else if fraction >= 1.0 {
            start + length
        } else {
            display.snap(start + length * fraction)
        }
    };
    let (first, last) = (edge(from), edge(to));
    (first, last - first)
}

/// Where `command` puts `window`, at its first size (`Share::Half` for the
/// halves). `resizable` is false for windows whose size cannot be set;
/// presets that resize them are refused.
pub fn plan(
    command: WindowCommand,
    window: Rect,
    displays: &[Display],
    resizable: bool,
) -> Result<Placement, LayoutError> {
    plan_with(command, Share::Half, window, displays, resizable)
}

/// As `plan`, with the halves taking `share` of the area.
pub fn plan_with(
    command: WindowCommand,
    share: Share,
    window: Rect,
    displays: &[Display],
    resizable: bool,
) -> Result<Placement, LayoutError> {
    if command.needs_resizing() && !resizable {
        return Err(LayoutError::NotResizable);
    }
    let current = display_of(&window, displays).ok_or(LayoutError::NoDisplay)?;
    let display = &displays[current];
    let area = display.visible;
    let columns = |from: f64, to: f64| {
        let (x, width) = span(display, area.x, area.width, from, to);
        Rect::new(x, area.y, width, area.height)
    };
    let rows = |from: f64, to: f64| {
        let (y, height) = span(display, area.y, area.height, from, to);
        Rect::new(area.x, y, area.width, height)
    };
    let quarter = |(left, right): (f64, f64), (top, bottom): (f64, f64)| {
        let (x, width) = span(display, area.x, area.width, left, right);
        let (y, height) = span(display, area.y, area.height, top, bottom);
        Rect::new(x, y, width, height)
    };
    // Thirds split the longer side: columns on a landscape (or square)
    // area, rows on a portrait one.
    let thirds = |from: f64, to: f64| {
        if area.width >= area.height {
            columns(from, to)
        } else {
            rows(from, to)
        }
    };
    const FIRST: (f64, f64) = (0.0, 0.5);
    const SECOND: (f64, f64) = (0.5, 1.0);
    let frame = match command {
        WindowCommand::LeftHalf => columns(0.0, share.size()),
        WindowCommand::RightHalf => columns(share.rest(), 1.0),
        WindowCommand::TopHalf => rows(0.0, share.size()),
        WindowCommand::BottomHalf => rows(share.rest(), 1.0),
        WindowCommand::TopLeftQuarter => quarter(FIRST, FIRST),
        WindowCommand::TopRightQuarter => quarter(SECOND, FIRST),
        WindowCommand::BottomLeftQuarter => quarter(FIRST, SECOND),
        WindowCommand::BottomRightQuarter => quarter(SECOND, SECOND),
        WindowCommand::FirstThird => thirds(0.0, ONE_THIRD),
        WindowCommand::CenterThird => thirds(ONE_THIRD, TWO_THIRDS),
        WindowCommand::LastThird => thirds(TWO_THIRDS, 1.0),
        WindowCommand::FirstTwoThirds => thirds(0.0, TWO_THIRDS),
        WindowCommand::LastTwoThirds => thirds(ONE_THIRD, 1.0),
        WindowCommand::Maximize => area,
        WindowCommand::Center => {
            let width = window.width.min(area.width);
            let height = window.height.min(area.height);
            Rect::new(
                display.snap(area.x + (area.width - width) / 2.0),
                display.snap(area.y + (area.height - height) / 2.0),
                width,
                height,
            )
        }
        WindowCommand::NextDisplay | WindowCommand::PreviousDisplay => {
            let backwards = command == WindowCommand::PreviousDisplay;
            let next =
                next_display(current, displays, backwards).ok_or(LayoutError::OnlyOneDisplay)?;
            let target = &displays[next];
            let to = target.visible;
            let (scale_x, scale_y) = (to.width / area.width, to.height / area.height);
            let (width, height) = if resizable {
                (window.width * scale_x, window.height * scale_y)
            } else {
                (window.width, window.height)
            };
            let moved = Rect::new(
                target.snap(to.x + (window.x - area.x) * scale_x),
                target.snap(to.y + (window.y - area.y) * scale_y),
                if resizable { target.snap(width) } else { width },
                if resizable {
                    target.snap(height)
                } else {
                    height
                },
            );
            return Ok(Placement {
                frame: fit_inside(moved, &to, resizable),
                area: to,
            });
        }
    };
    Ok(Placement { frame, area })
}

/// Which edge of the area a target frame is attached to, along one axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Anchor {
    Start,
    End,
    Middle,
}

/// Edges within this distance count as touching (coordinates are points or
/// pixels; a frame planned against an edge sits exactly on it).
const EDGE_TOLERANCE: f64 = 1.0;

fn anchor(start: f64, end: f64, area_start: f64, area_end: f64) -> Anchor {
    let at_start = (start - area_start).abs() <= EDGE_TOLERANCE;
    let at_end = (end - area_end).abs() <= EDGE_TOLERANCE;
    match (at_start, at_end) {
        (true, _) => Anchor::Start,
        (false, true) => Anchor::End,
        (false, false) => Anchor::Middle,
    }
}

fn settle_axis(
    (start, length): (f64, f64),
    actual_length: f64,
    (area_start, area_end): (f64, f64),
) -> f64 {
    let wanted = if (actual_length - length).abs() <= EDGE_TOLERANCE {
        start
    } else {
        match anchor(start, start + length, area_start, area_end) {
            Anchor::Start => area_start,
            Anchor::End => area_end - actual_length,
            Anchor::Middle => start + (length - actual_length) / 2.0,
        }
    };
    clamp_start(wanted, actual_length, area_start, area_end)
}

/// Where a window goes once it has taken its own size instead of the
/// planned one (a minimum size, or a terminal that resizes in whole
/// character cells): it keeps to the edge the plan attached it to (the
/// right half stays against the right edge), or stays centred where the
/// plan put it, and is kept inside the area when it fits.
pub fn settle(target: Rect, actual_width: f64, actual_height: f64, area: &Rect) -> Rect {
    Rect::new(
        settle_axis(
            (target.x, target.width),
            actual_width,
            (area.x, area.right()),
        ),
        settle_axis(
            (target.y, target.height),
            actual_height,
            (area.y, area.bottom()),
        ),
        actual_width,
        actual_height,
    )
}

/// Windows: whether a window is in (borderless) full screen: it covers its
/// whole monitor and has no title bar. A maximized window also covers the
/// monitor with its invisible borders, and a minimized one keeps its old
/// rectangle, so neither counts.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn looks_full_screen(
    outer: &Rect,
    monitor: &Rect,
    has_caption: bool,
    maximized: bool,
    minimized: bool,
) -> bool {
    !maximized
        && !minimized
        && !has_caption
        && outer.x <= monitor.x
        && outer.y <= monitor.y
        && outer.right() >= monitor.right()
        && outer.bottom() >= monitor.bottom()
}

/// Windows: the rectangle to hand to `SetWindowPos` so the visible frame
/// lands on `target`. `outer` is the window rectangle now (with the
/// invisible resize borders DWM draws around it) and `visible` its extended
/// frame bounds; the difference is added back on every side.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn outer_for(target: Rect, outer: Rect, visible: Rect) -> Rect {
    let left = visible.x - outer.x;
    let top = visible.y - outer.y;
    let right = outer.right() - visible.right();
    let bottom = outer.bottom() - visible.bottom();
    Rect::new(
        target.x - left,
        target.y - top,
        target.width + left + right,
        target.height + top + bottom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(frame: Rect, visible: Rect, pixels_per_unit: f64) -> Display {
        Display {
            frame,
            visible,
            pixels_per_unit,
        }
    }

    /// A MacBook display in points: 24 pt menu bar, Dock at the bottom.
    fn retina() -> Display {
        display(
            Rect::new(0.0, 0.0, 1512.0, 982.0),
            Rect::new(0.0, 24.0, 1512.0, 888.0),
            2.0,
        )
    }

    /// A 1x external display to the right, slightly lower, with a menu bar.
    fn external() -> Display {
        display(
            Rect::new(1512.0, 100.0, 1920.0, 1080.0),
            Rect::new(1512.0, 125.0, 1920.0, 1055.0),
            1.0,
        )
    }

    fn placed(command: WindowCommand, window: Rect, displays: &[Display]) -> Rect {
        plan(command, window, displays, true).unwrap().frame
    }

    #[test]
    fn halves_and_maximize_fill_the_visible_area() {
        let displays = [retina()];
        let window = Rect::new(100.0, 100.0, 600.0, 400.0);
        assert_eq!(
            placed(WindowCommand::LeftHalf, window, &displays),
            Rect::new(0.0, 24.0, 756.0, 888.0)
        );
        assert_eq!(
            placed(WindowCommand::RightHalf, window, &displays),
            Rect::new(756.0, 24.0, 756.0, 888.0)
        );
        assert_eq!(
            placed(WindowCommand::TopHalf, window, &displays),
            Rect::new(0.0, 24.0, 1512.0, 444.0)
        );
        assert_eq!(
            placed(WindowCommand::BottomHalf, window, &displays),
            Rect::new(0.0, 468.0, 1512.0, 444.0)
        );
        assert_eq!(
            placed(WindowCommand::Maximize, window, &displays),
            retina().visible
        );
    }

    #[test]
    fn halves_of_an_odd_size_tile_without_a_gap() {
        // 1x: the split is rounded to a whole pixel and both halves meet there.
        let odd = display(
            Rect::new(0.0, 0.0, 1001.0, 801.0),
            Rect::new(0.0, 0.0, 1001.0, 801.0),
            1.0,
        );
        let window = Rect::new(10.0, 10.0, 100.0, 100.0);
        let left = placed(WindowCommand::LeftHalf, window, &[odd]);
        let right = placed(WindowCommand::RightHalf, window, &[odd]);
        assert_eq!(left.right(), right.x);
        assert_eq!(right.right(), 1001.0);
        assert_eq!(left.x.fract() + left.width.fract(), 0.0);
        let top = placed(WindowCommand::TopHalf, window, &[odd]);
        let bottom = placed(WindowCommand::BottomHalf, window, &[odd]);
        assert_eq!(top.bottom(), bottom.y);
        assert_eq!(bottom.bottom(), 801.0);
        // 2x: half points are whole device pixels, so the split stays exact.
        let retina_odd = Display {
            pixels_per_unit: 2.0,
            ..odd
        };
        let left = placed(WindowCommand::LeftHalf, window, &[retina_odd]);
        assert_eq!(left.width, 500.5);
    }

    #[test]
    fn quarters_split_the_visible_area_in_four() {
        let displays = [retina()];
        let window = Rect::new(100.0, 100.0, 600.0, 400.0);
        for (command, expected) in [
            (
                WindowCommand::TopLeftQuarter,
                Rect::new(0.0, 24.0, 756.0, 444.0),
            ),
            (
                WindowCommand::TopRightQuarter,
                Rect::new(756.0, 24.0, 756.0, 444.0),
            ),
            (
                WindowCommand::BottomLeftQuarter,
                Rect::new(0.0, 468.0, 756.0, 444.0),
            ),
            (
                WindowCommand::BottomRightQuarter,
                Rect::new(756.0, 468.0, 756.0, 444.0),
            ),
        ] {
            assert_eq!(placed(command, window, &displays), expected, "{command:?}");
        }
    }

    #[test]
    fn thirds_are_columns_on_a_landscape_display() {
        let displays = [retina()];
        let window = Rect::new(100.0, 100.0, 600.0, 400.0);
        for (command, expected) in [
            (
                WindowCommand::FirstThird,
                Rect::new(0.0, 24.0, 504.0, 888.0),
            ),
            (
                WindowCommand::CenterThird,
                Rect::new(504.0, 24.0, 504.0, 888.0),
            ),
            (
                WindowCommand::LastThird,
                Rect::new(1008.0, 24.0, 504.0, 888.0),
            ),
            (
                WindowCommand::FirstTwoThirds,
                Rect::new(0.0, 24.0, 1008.0, 888.0),
            ),
            (
                WindowCommand::LastTwoThirds,
                Rect::new(504.0, 24.0, 1008.0, 888.0),
            ),
        ] {
            assert_eq!(placed(command, window, &displays), expected, "{command:?}");
        }
    }

    #[test]
    fn thirds_are_rows_on_a_portrait_display() {
        // A 1x monitor turned on its side, taskbar at the bottom.
        let portrait = display(
            Rect::new(0.0, 0.0, 1080.0, 1920.0),
            Rect::new(0.0, 0.0, 1080.0, 1872.0),
            1.0,
        );
        let window = Rect::new(100.0, 100.0, 600.0, 400.0);
        let at = |command| placed(command, window, &[portrait]);
        assert_eq!(
            at(WindowCommand::FirstThird),
            Rect::new(0.0, 0.0, 1080.0, 624.0)
        );
        assert_eq!(
            at(WindowCommand::CenterThird),
            Rect::new(0.0, 624.0, 1080.0, 624.0)
        );
        assert_eq!(
            at(WindowCommand::LastThird),
            Rect::new(0.0, 1248.0, 1080.0, 624.0)
        );
        assert_eq!(
            at(WindowCommand::FirstTwoThirds),
            Rect::new(0.0, 0.0, 1080.0, 1248.0)
        );
        assert_eq!(
            at(WindowCommand::LastTwoThirds),
            Rect::new(0.0, 624.0, 1080.0, 1248.0)
        );
        // Halves and quarters keep their sides whatever the shape.
        assert_eq!(
            at(WindowCommand::LeftHalf),
            Rect::new(0.0, 0.0, 540.0, 1872.0)
        );
        assert_eq!(
            at(WindowCommand::BottomRightQuarter),
            Rect::new(540.0, 936.0, 540.0, 936.0)
        );
        // A square area counts as landscape: columns.
        let square = display(
            Rect::new(0.0, 0.0, 900.0, 900.0),
            Rect::new(0.0, 0.0, 900.0, 900.0),
            1.0,
        );
        assert_eq!(
            placed(WindowCommand::FirstThird, window, &[square]),
            Rect::new(0.0, 0.0, 300.0, 900.0)
        );
    }

    #[test]
    fn thirds_of_an_odd_size_tile_without_a_gap() {
        let odd = display(
            Rect::new(0.0, 0.0, 1000.0, 700.0),
            Rect::new(0.0, 0.0, 1000.0, 700.0),
            1.0,
        );
        let window = Rect::new(10.0, 10.0, 100.0, 100.0);
        let at = |command| placed(command, window, &[odd]);
        let (first, center, last) = (
            at(WindowCommand::FirstThird),
            at(WindowCommand::CenterThird),
            at(WindowCommand::LastThird),
        );
        assert_eq!(first, Rect::new(0.0, 0.0, 333.0, 700.0));
        assert_eq!(center.x, first.right());
        assert_eq!(last.x, center.right());
        assert_eq!(last.right(), 1000.0);
        // Two thirds meet the third beside them at the same edge.
        assert_eq!(at(WindowCommand::FirstTwoThirds).right(), last.x);
        assert_eq!(at(WindowCommand::LastTwoThirds).x, first.right());
        assert_eq!(at(WindowCommand::LastTwoThirds).right(), 1000.0);
        for frame in [first, center, last] {
            assert_eq!(frame.x.fract() + frame.width.fract(), 0.0, "{frame:?}");
        }
    }

    #[test]
    fn halves_take_their_share_of_the_area() {
        let displays = [retina()];
        let window = Rect::new(100.0, 100.0, 600.0, 400.0);
        let at = |command, share| {
            plan_with(command, share, window, &displays, true)
                .unwrap()
                .frame
        };
        assert_eq!(
            at(WindowCommand::LeftHalf, Share::Half),
            placed(WindowCommand::LeftHalf, window, &displays)
        );
        assert_eq!(
            at(WindowCommand::LeftHalf, Share::TwoThirds),
            Rect::new(0.0, 24.0, 1008.0, 888.0)
        );
        assert_eq!(
            at(WindowCommand::LeftHalf, Share::OneThird),
            Rect::new(0.0, 24.0, 504.0, 888.0)
        );
        assert_eq!(
            at(WindowCommand::RightHalf, Share::TwoThirds),
            Rect::new(504.0, 24.0, 1008.0, 888.0)
        );
        assert_eq!(
            at(WindowCommand::RightHalf, Share::OneThird),
            Rect::new(1008.0, 24.0, 504.0, 888.0)
        );
        assert_eq!(
            at(WindowCommand::TopHalf, Share::TwoThirds),
            Rect::new(0.0, 24.0, 1512.0, 592.0)
        );
        assert_eq!(
            at(WindowCommand::BottomHalf, Share::TwoThirds),
            Rect::new(0.0, 320.0, 1512.0, 592.0)
        );
        assert_eq!(
            at(WindowCommand::BottomHalf, Share::OneThird),
            Rect::new(0.0, 616.0, 1512.0, 296.0)
        );
        // Other presets ignore the share.
        assert_eq!(
            at(WindowCommand::FirstThird, Share::TwoThirds),
            placed(WindowCommand::FirstThird, window, &displays)
        );
        assert_eq!(Share::Half.next(), Share::TwoThirds);
        assert_eq!(Share::TwoThirds.next(), Share::OneThird);
        assert_eq!(Share::OneThird.next(), Share::Half);
    }

    #[test]
    fn every_resizing_preset_is_refused_for_a_fixed_size_window() {
        let window = Rect::new(100.0, 100.0, 500.0, 300.0);
        for command in WindowCommand::ALL {
            let refused =
                plan(command, window, &[retina()], false) == Err(LayoutError::NotResizable);
            assert_eq!(refused, command.needs_resizing(), "{command:?}");
            assert!(!command.cycles() || command.needs_resizing());
        }
    }

    #[test]
    fn center_keeps_the_size_and_shrinks_a_window_too_large() {
        let displays = [retina()];
        let window = Rect::new(900.0, 500.0, 600.0, 401.0);
        let centered = placed(WindowCommand::Center, window, &displays);
        assert_eq!(centered, Rect::new(456.0, 267.5, 600.0, 401.0));
        let huge = Rect::new(-50.0, 0.0, 3000.0, 2000.0);
        assert_eq!(
            placed(WindowCommand::Center, huge, &displays),
            retina().visible
        );
        // A window that cannot be resized is still centred.
        let fixed = plan(WindowCommand::Center, window, &displays, false).unwrap();
        assert_eq!(fixed.frame, centered);
    }

    #[test]
    fn a_window_belongs_to_the_display_it_overlaps_most() {
        let displays = [retina(), external()];
        // Mostly on the external display, though its corner is on the Retina.
        let straddling = Rect::new(1400.0, 200.0, 800.0, 600.0);
        assert_eq!(display_of(&straddling, &displays), Some(1));
        let mostly_left = Rect::new(900.0, 200.0, 800.0, 600.0);
        assert_eq!(display_of(&mostly_left, &displays), Some(0));
        // Off every display: the nearest one.
        let lost = Rect::new(5000.0, 300.0, 400.0, 300.0);
        assert_eq!(display_of(&lost, &displays), Some(1));
        assert_eq!(display_of(&straddling, &[]), None);
        assert_eq!(
            placed(WindowCommand::LeftHalf, straddling, &displays),
            Rect::new(1512.0, 125.0, 960.0, 1055.0)
        );
    }

    #[test]
    fn next_display_keeps_relative_position_and_size() {
        let displays = [retina(), external()];
        // A quarter of the Retina's visible area, at its centre.
        let window = Rect::new(378.0, 246.0, 756.0, 444.0);
        let moved = plan(WindowCommand::NextDisplay, window, &displays, true).unwrap();
        assert_eq!(moved.area, external().visible);
        assert_eq!(
            moved.frame,
            Rect::new(1992.0, 388.75, 960.0, 527.5).snap_for_test(1.0)
        );
        // And back, wrapping around.
        let back = placed(WindowCommand::NextDisplay, moved.frame, &displays);
        assert!(back.approx_eq(&window, 1.0), "{back:?}");
        // With two displays the previous one is the next one.
        let previous = plan(WindowCommand::PreviousDisplay, window, &displays, true).unwrap();
        assert_eq!(previous, moved);
    }

    #[test]
    fn next_display_with_one_display_is_refused() {
        let window = Rect::new(0.0, 30.0, 300.0, 300.0);
        assert_eq!(
            plan(WindowCommand::NextDisplay, window, &[retina()], true),
            Err(LayoutError::OnlyOneDisplay)
        );
        assert_eq!(
            plan(WindowCommand::PreviousDisplay, window, &[retina()], true),
            Err(LayoutError::OnlyOneDisplay)
        );
        assert_eq!(
            plan(WindowCommand::Maximize, window, &[], true),
            Err(LayoutError::NoDisplay)
        );
    }

    #[test]
    fn a_window_that_cannot_resize_is_only_moved() {
        let displays = [retina(), external()];
        let window = Rect::new(100.0, 100.0, 500.0, 300.0);
        assert_eq!(
            plan(WindowCommand::LeftHalf, window, &displays, false),
            Err(LayoutError::NotResizable)
        );
        let moved = plan(WindowCommand::NextDisplay, window, &displays, false).unwrap();
        assert_eq!((moved.frame.width, moved.frame.height), (500.0, 300.0));
        assert!(moved.frame.x >= 1512.0);
    }

    #[test]
    fn next_display_goes_left_to_right_across_negative_coordinates() {
        // Windows, physical pixels: a 1.5x 4K monitor left of and above the
        // primary 1080p one, a 1x portrait monitor on the right. The taskbar
        // is at the bottom of the primary only.
        let left = display(
            Rect::new(-3840.0, -400.0, 3840.0, 2160.0),
            Rect::new(-3840.0, -400.0, 3840.0, 2160.0),
            1.0,
        );
        let primary = display(
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            Rect::new(0.0, 0.0, 1920.0, 1032.0),
            1.0,
        );
        let portrait = display(
            Rect::new(1920.0, -300.0, 1080.0, 1920.0),
            Rect::new(1920.0, -300.0, 1080.0, 1920.0),
            1.0,
        );
        // Listed in the OS's order, which is not left to right.
        let displays = [primary, portrait, left];
        let on_left = Rect::new(-3840.0, -400.0, 1920.0, 2160.0);
        assert_eq!(display_of(&on_left, &displays), Some(2));
        assert_eq!(
            placed(WindowCommand::RightHalf, on_left, &displays),
            Rect::new(-1920.0, -400.0, 1920.0, 2160.0)
        );
        // Left half of the 4K monitor becomes the left half of the primary.
        let on_primary = placed(WindowCommand::NextDisplay, on_left, &displays);
        assert_eq!(on_primary, Rect::new(0.0, 0.0, 960.0, 1032.0));
        let on_portrait = placed(WindowCommand::NextDisplay, on_primary, &displays);
        assert_eq!(on_portrait, Rect::new(1920.0, -300.0, 540.0, 1920.0));
        let wrapped = placed(WindowCommand::NextDisplay, on_portrait, &displays);
        assert_eq!(wrapped, on_left);
        // Previous display goes the same way back, right to left.
        let back_wrapped = placed(WindowCommand::PreviousDisplay, on_left, &displays);
        assert_eq!(back_wrapped, on_portrait);
        let back_primary = placed(WindowCommand::PreviousDisplay, on_portrait, &displays);
        assert_eq!(back_primary, on_primary);
        let back_left = placed(WindowCommand::PreviousDisplay, on_primary, &displays);
        assert_eq!(back_left, on_left);
    }

    #[test]
    fn mixed_scales_round_to_each_displays_own_pixels() {
        // macOS points: a 2x Retina and a 1x display whose visible area has
        // an odd height. Centre on each rounds to its own device pixels.
        let odd = display(
            Rect::new(1512.0, 0.0, 1920.0, 1081.0),
            Rect::new(1512.0, 25.0, 1920.0, 1056.0),
            1.0,
        );
        let displays = [retina(), odd];
        let window = Rect::new(1600.0, 100.0, 801.0, 401.0);
        let centered = placed(WindowCommand::Center, window, &displays);
        assert_eq!(centered.x.fract(), 0.0);
        assert_eq!(centered.y.fract(), 0.0);
        let on_retina = placed(
            WindowCommand::Center,
            Rect::new(10.0, 30.0, 801.0, 401.0),
            &displays,
        );
        assert_eq!(on_retina.x, 355.5);
        assert_eq!((on_retina.x * 2.0).fract(), 0.0);
        // Moving between them rounds to the destination's pixels.
        let moved = placed(
            WindowCommand::NextDisplay,
            Rect::new(0.5, 24.5, 755.5, 443.5),
            &displays,
        );
        for value in [moved.x, moved.y, moved.width, moved.height] {
            assert_eq!(value.fract(), 0.0, "{moved:?}");
        }
    }

    #[test]
    fn appkit_frames_are_flipped_against_the_primary_display() {
        let primary_height = 982.0;
        // The primary itself: menu bar at the top, Dock 70 pt high.
        let visible = from_cocoa(Rect::new(0.0, 70.0, 1512.0, 888.0), primary_height);
        assert_eq!(visible, Rect::new(0.0, 24.0, 1512.0, 888.0));
        // A display placed above the primary has negative y.
        let above = from_cocoa(Rect::new(-200.0, 982.0, 1920.0, 1080.0), primary_height);
        assert_eq!(above, Rect::new(-200.0, -1080.0, 1920.0, 1080.0));
        // One below it, shifted left (negative x), starts under the primary.
        let below = from_cocoa(Rect::new(-1000.0, -1440.0, 2560.0, 1440.0), primary_height);
        assert_eq!(below, Rect::new(-1000.0, 982.0, 2560.0, 1440.0));
    }

    #[test]
    fn origin_shifted_arrangement_from_appkit() {
        // The primary is the right display; the other sits left and above.
        let primary_height = 1080.0;
        let primary = display(
            from_cocoa(Rect::new(0.0, 0.0, 1920.0, 1080.0), primary_height),
            from_cocoa(Rect::new(0.0, 0.0, 1920.0, 1055.0), primary_height),
            1.0,
        );
        let upper_left = display(
            from_cocoa(Rect::new(-1512.0, 600.0, 1512.0, 982.0), primary_height),
            from_cocoa(Rect::new(-1512.0, 600.0, 1512.0, 958.0), primary_height),
            2.0,
        );
        assert_eq!(upper_left.frame, Rect::new(-1512.0, -502.0, 1512.0, 982.0));
        assert_eq!(
            upper_left.visible,
            Rect::new(-1512.0, -478.0, 1512.0, 958.0)
        );
        let displays = [primary, upper_left];
        let window = Rect::new(-1400.0, -300.0, 600.0, 400.0);
        assert_eq!(display_of(&window, &displays), Some(1));
        assert_eq!(
            placed(WindowCommand::BottomHalf, window, &displays),
            Rect::new(-1512.0, 1.0, 1512.0, 479.0)
        );
        // Next display from the left one is the primary, to its right.
        let moved = plan(WindowCommand::NextDisplay, window, &displays, true).unwrap();
        assert_eq!(moved.area, primary.visible);
    }

    #[test]
    fn a_window_with_a_minimum_size_keeps_to_its_edge() {
        let area = Rect::new(0.0, 24.0, 1512.0, 888.0);
        // Right half asked for 756 wide; the app insists on 900.
        let right = Rect::new(756.0, 24.0, 756.0, 888.0);
        assert_eq!(
            settle(right, 900.0, 888.0, &area),
            Rect::new(612.0, 24.0, 900.0, 888.0)
        );
        let left = Rect::new(0.0, 24.0, 756.0, 888.0);
        assert_eq!(
            settle(left, 900.0, 888.0, &area),
            Rect::new(0.0, 24.0, 900.0, 888.0)
        );
        // Bottom half of a window whose height steps by text rows.
        let bottom = Rect::new(0.0, 468.0, 1512.0, 444.0);
        assert_eq!(
            settle(bottom, 1512.0, 437.0, &area),
            Rect::new(0.0, 475.0, 1512.0, 437.0)
        );
        // A centred window stays centred on its planned centre.
        let centered = Rect::new(456.0, 268.0, 600.0, 400.0);
        assert_eq!(
            settle(centered, 640.0, 400.0, &area),
            Rect::new(436.0, 268.0, 640.0, 400.0)
        );
        // Same size: nothing moves.
        assert_eq!(settle(right, 756.0, 888.0, &area), right);
        // Larger than the area: top-left, so the title bar stays reachable.
        assert_eq!(
            settle(right, 2000.0, 1000.0, &area),
            Rect::new(0.0, 24.0, 2000.0, 1000.0)
        );
    }

    #[test]
    fn windows_borders_are_added_around_the_visible_frame() {
        // Windows 10/11: 7 px invisible borders left, right and bottom.
        let outer = Rect::new(93.0, 100.0, 814.0, 607.0);
        let visible = Rect::new(100.0, 100.0, 800.0, 600.0);
        let target = Rect::new(0.0, 0.0, 960.0, 1032.0);
        assert_eq!(
            outer_for(target, outer, visible),
            Rect::new(-7.0, 0.0, 974.0, 1039.0)
        );
        // Without borders (DWM off, or a borderless window) nothing changes.
        assert_eq!(outer_for(target, visible, visible), target);
    }

    #[test]
    fn next_display_goes_top_to_bottom_in_a_column() {
        // A laptop under an external display, both left-aligned.
        let upper = display(
            Rect::new(0.0, -1080.0, 1920.0, 1080.0),
            Rect::new(0.0, -1055.0, 1920.0, 1055.0),
            1.0,
        );
        let lower = retina();
        let displays = [lower, upper];
        let on_lower = Rect::new(0.0, 24.0, 756.0, 888.0);
        let on_upper = placed(WindowCommand::NextDisplay, on_lower, &displays);
        assert_eq!(on_upper, Rect::new(0.0, -1055.0, 960.0, 1055.0));
        let back = placed(WindowCommand::NextDisplay, on_upper, &displays);
        assert_eq!(back, on_lower);
        let previous = placed(WindowCommand::PreviousDisplay, on_lower, &displays);
        assert_eq!(previous, on_upper);
    }

    #[test]
    fn non_finite_values_never_panic() {
        let area = Rect::new(0.0, 24.0, 1512.0, 888.0);
        for (width, height) in [
            (f64::NAN, 400.0),
            (f64::INFINITY, 400.0),
            (400.0, f64::NEG_INFINITY),
        ] {
            let settled = settle(Rect::new(10.0, 30.0, 500.0, 400.0), width, height, &area);
            assert!(
                settled.x.is_finite() && settled.y.is_finite(),
                "{settled:?}"
            );
        }
        assert_eq!(clamp_start(f64::NAN, 10.0, 0.0, 100.0), 0.0);
        assert_eq!(clamp_start(50.0, f64::NAN, 0.0, 100.0), 0.0);
        assert_eq!(clamp_start(50.0, 10.0, 0.0, f64::NAN), 0.0);
        assert_eq!(clamp_start(95.0, 10.0, 0.0, 100.0), 90.0);
        // Planning with a broken window does not panic either.
        let broken = Rect::new(f64::NAN, f64::INFINITY, f64::NAN, 1.0);
        for command in WindowCommand::ALL {
            let _ = plan(command, broken, &[retina(), external()], true);
        }
    }

    #[test]
    fn full_screen_is_a_captionless_window_over_the_whole_monitor() {
        let monitor = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let covering = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        assert!(looks_full_screen(&covering, &monitor, false, false, false));
        // A maximized window spills its borders over the edges.
        let maximized = Rect::new(-8.0, -8.0, 1936.0, 1096.0);
        assert!(!looks_full_screen(&maximized, &monitor, false, true, false));
        assert!(!looks_full_screen(&maximized, &monitor, true, false, false));
        assert!(!looks_full_screen(&covering, &monitor, false, false, true));
        let smaller = Rect::new(0.0, 0.0, 1920.0, 1040.0);
        assert!(!looks_full_screen(&smaller, &monitor, false, false, false));
    }

    #[test]
    fn displays_without_a_size_are_ignored() {
        let broken = display(
            Rect::new(0.0, 0.0, 0.0, 0.0),
            Rect::new(0.0, 0.0, f64::NAN, 10.0),
            1.0,
        );
        let window = Rect::new(0.0, 30.0, 300.0, 300.0);
        assert_eq!(display_of(&window, &[broken]), None);
        assert_eq!(display_of(&window, &[broken, retina()]), Some(1));
        assert_eq!(
            plan(
                WindowCommand::NextDisplay,
                window,
                &[broken, retina()],
                true
            ),
            Err(LayoutError::OnlyOneDisplay)
        );
        assert_eq!(
            plan(
                WindowCommand::PreviousDisplay,
                window,
                &[broken, retina()],
                true
            ),
            Err(LayoutError::OnlyOneDisplay)
        );
        let no_scale = Display {
            pixels_per_unit: f64::NAN,
            ..retina()
        };
        assert_eq!(no_scale.snap(10.4), 10.0);
    }

    impl Rect {
        fn snap_for_test(self, scale: f64) -> Self {
            let snap = |value: f64| (value * scale).round() / scale;
            Rect::new(
                snap(self.x),
                snap(self.y),
                snap(self.width),
                snap(self.height),
            )
        }
    }
}
