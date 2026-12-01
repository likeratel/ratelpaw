//! Pressing a half's shortcut again changes its size (pure, tested).
//!
//! The left half's shortcut pressed again on the same
//! window makes it the left 2/3, then the left 1/3, then the left half
//! again; the other halves do the same along their side. A press counts as
//! a repeat only when all of these hold:
//!
//! - it is the same preset as the last window arrangement ratelpaw made
//!   (any other preset in between, from a shortcut or the launcher, starts
//!   over at 1/2);
//! - it is the same window (`NativeWindow::id`);
//! - the window's frame is still the one that arrangement left it with
//!   (read back after it was applied, so a window that kept a minimum
//!   size still counts), within `FRAME_TOLERANCE`: moving or resizing it
//!   by hand starts over.
//!
//! There is no time limit. Only global shortcuts move on to the next size;
//! a launcher command always places the first size (typing a command is a
//! fresh choice), but it is remembered, so its shortcut pressed afterwards
//! continues from there.

use super::layout::{Rect, Share, WindowCommand};

/// A frame within this distance of the remembered one counts as unchanged
/// (points or pixels).
const FRAME_TOLERANCE: f64 = 1.0;

/// The last arrangement ratelpaw made, remembered to tell a repeat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastArrangement<W> {
    pub window: W,
    pub command: WindowCommand,
    pub share: Share,
    /// The window's frame right after it was arranged.
    pub frame: Rect,
}

/// Where an arrangement was asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Repeat {
    /// A global shortcut: a repeat moves on to the next size.
    Cycle,
    /// A launcher command: always the first size.
    FirstSize,
}

/// The size `command` gives `window`, whose frame is `frame` now, after
/// `last`.
pub fn share_for<W: PartialEq>(
    last: Option<&LastArrangement<W>>,
    window: &W,
    command: WindowCommand,
    frame: &Rect,
    repeat: Repeat,
) -> Share {
    if !command.cycles() || repeat == Repeat::FirstSize {
        return Share::Half;
    }
    match last {
        Some(last)
            if last.command == command
                && last.window == *window
                && last.frame.approx_eq(frame, FRAME_TOLERANCE) =>
        {
            last.share.next()
        }
        _ => Share::Half,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT_HALF: Rect = Rect::new(0.0, 24.0, 756.0, 888.0);
    const LEFT_TWO_THIRDS: Rect = Rect::new(0.0, 24.0, 1008.0, 888.0);
    const LEFT_THIRD: Rect = Rect::new(0.0, 24.0, 504.0, 888.0);

    fn last(command: WindowCommand, share: Share, frame: Rect) -> LastArrangement<u32> {
        LastArrangement {
            window: 7,
            command,
            share,
            frame,
        }
    }

    fn next(
        previous: Option<&LastArrangement<u32>>,
        window: u32,
        command: WindowCommand,
        frame: Rect,
    ) -> Share {
        share_for(previous, &window, command, &frame, Repeat::Cycle)
    }

    #[test]
    fn the_same_half_again_goes_two_thirds_one_third_and_back() {
        let command = WindowCommand::LeftHalf;
        let after_half = last(command, Share::Half, LEFT_HALF);
        assert_eq!(
            next(Some(&after_half), 7, command, LEFT_HALF),
            Share::TwoThirds
        );
        let after_two_thirds = last(command, Share::TwoThirds, LEFT_TWO_THIRDS);
        assert_eq!(
            next(Some(&after_two_thirds), 7, command, LEFT_TWO_THIRDS),
            Share::OneThird
        );
        let after_third = last(command, Share::OneThird, LEFT_THIRD);
        assert_eq!(
            next(Some(&after_third), 7, command, LEFT_THIRD),
            Share::Half
        );
    }

    #[test]
    fn the_first_press_is_a_half() {
        assert_eq!(
            next(None, 7, WindowCommand::TopHalf, LEFT_HALF),
            Share::Half
        );
    }

    #[test]
    fn another_preset_starts_over() {
        let after_left = last(WindowCommand::LeftHalf, Share::TwoThirds, LEFT_TWO_THIRDS);
        assert_eq!(
            next(
                Some(&after_left),
                7,
                WindowCommand::RightHalf,
                LEFT_TWO_THIRDS
            ),
            Share::Half
        );
        let after_maximize = last(WindowCommand::Maximize, Share::Half, LEFT_HALF);
        assert_eq!(
            next(Some(&after_maximize), 7, WindowCommand::LeftHalf, LEFT_HALF),
            Share::Half
        );
    }

    #[test]
    fn another_window_starts_over() {
        let after_half = last(WindowCommand::LeftHalf, Share::Half, LEFT_HALF);
        assert_eq!(
            next(Some(&after_half), 8, WindowCommand::LeftHalf, LEFT_HALF),
            Share::Half
        );
    }

    #[test]
    fn a_window_moved_or_resized_since_starts_over() {
        let after_half = last(WindowCommand::LeftHalf, Share::Half, LEFT_HALF);
        let moved = Rect::new(40.0, 24.0, 756.0, 888.0);
        assert_eq!(
            next(Some(&after_half), 7, WindowCommand::LeftHalf, moved),
            Share::Half
        );
        let resized = Rect::new(0.0, 24.0, 700.0, 888.0);
        assert_eq!(
            next(Some(&after_half), 7, WindowCommand::LeftHalf, resized),
            Share::Half
        );
        // Rounding by the app (under a point) still counts as unchanged.
        let rounded = Rect::new(0.0, 24.5, 756.0, 887.5);
        assert_eq!(
            next(Some(&after_half), 7, WindowCommand::LeftHalf, rounded),
            Share::TwoThirds
        );
    }

    #[test]
    fn a_launcher_command_always_places_the_first_size() {
        let after_half = last(WindowCommand::LeftHalf, Share::Half, LEFT_HALF);
        assert_eq!(
            share_for(
                Some(&after_half),
                &7,
                WindowCommand::LeftHalf,
                &LEFT_HALF,
                Repeat::FirstSize
            ),
            Share::Half
        );
    }

    #[test]
    fn presets_other_than_halves_never_cycle() {
        for command in WindowCommand::ALL {
            let frame = LEFT_HALF;
            let previous = last(command, Share::Half, frame);
            let expected = if command.cycles() {
                Share::TwoThirds
            } else {
                Share::Half
            };
            assert_eq!(
                next(Some(&previous), 7, command, frame),
                expected,
                "{command:?}"
            );
        }
    }
}
