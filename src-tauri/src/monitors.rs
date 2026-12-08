//! Which screens get a pause window, and which one is the main screen.
//! Pure, so it can be tested without a display. Screens are compared by
//! physical position and size, because monitor names can be missing or
//! repeated.

/// One monitor, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The screens to cover during a break. Equal layouts mean nothing to redo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    screens: Vec<Screen>,
    main: Option<usize>,
}

impl Layout {
    /// `primary` is the OS main monitor, if known. Without it, or if it is
    /// not in `screens`, the top-left screen is the main one.
    pub fn new(mut screens: Vec<Screen>, primary: Option<Screen>) -> Self {
        screens.sort_unstable_by_key(|s| (s.y, s.x, s.width, s.height));
        screens.dedup();
        let main = primary
            .and_then(|p| screens.iter().position(|s| *s == p))
            .or(if screens.is_empty() { None } else { Some(0) });
        Self { screens, main }
    }

    /// Each screen with `true` for the main one.
    pub fn screens(&self) -> impl Iterator<Item = (Screen, bool)> + '_ {
        self.screens
            .iter()
            .enumerate()
            .map(|(i, s)| (*s, Some(i) == self.main))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Screen = Screen {
        x: 0,
        y: 0,
        width: 3024,
        height: 1964,
    };
    const LEFT: Screen = Screen {
        x: -2560,
        y: 0,
        width: 2560,
        height: 1440,
    };
    const ABOVE: Screen = Screen {
        x: 0,
        y: -1080,
        width: 1920,
        height: 1080,
    };

    fn mains(layout: &Layout) -> Vec<Screen> {
        layout
            .screens()
            .filter(|(_, m)| *m)
            .map(|(s, _)| s)
            .collect()
    }

    #[test]
    fn every_screen_is_covered_and_the_primary_is_main() {
        let layout = Layout::new(vec![LAPTOP, LEFT], Some(LAPTOP));
        assert_eq!(layout.screens().count(), 2);
        assert_eq!(mains(&layout), vec![LAPTOP]);
    }

    #[test]
    fn exactly_one_main_when_primary_is_unknown_or_gone() {
        assert_eq!(mains(&Layout::new(vec![LAPTOP, ABOVE], None)), vec![ABOVE]);
        assert_eq!(
            mains(&Layout::new(vec![LAPTOP, LEFT], Some(ABOVE))),
            vec![LEFT]
        );
    }

    #[test]
    fn no_screens_means_no_windows() {
        let layout = Layout::new(vec![], Some(LAPTOP));
        assert_eq!(layout.screens().count(), 0);
    }

    #[test]
    fn same_screens_in_another_order_is_not_a_change() {
        assert_eq!(
            Layout::new(vec![LAPTOP, LEFT], Some(LAPTOP)),
            Layout::new(vec![LEFT, LAPTOP], Some(LAPTOP))
        );
    }

    #[test]
    fn connect_disconnect_resize_and_new_primary_are_changes() {
        let before = Layout::new(vec![LAPTOP], Some(LAPTOP));
        assert_ne!(before, Layout::new(vec![LAPTOP, LEFT], Some(LAPTOP)));
        let both = Layout::new(vec![LAPTOP, LEFT], Some(LAPTOP));
        assert_ne!(both, Layout::new(vec![LAPTOP], Some(LAPTOP)));
        let scaled = Screen {
            width: 1512,
            height: 982,
            ..LAPTOP
        };
        assert_ne!(before, Layout::new(vec![scaled], Some(scaled)));
        assert_ne!(both, Layout::new(vec![LAPTOP, LEFT], Some(LEFT)));
    }

    #[test]
    fn duplicate_reports_of_one_screen_make_one_window() {
        let layout = Layout::new(vec![LAPTOP, LAPTOP], Some(LAPTOP));
        assert_eq!(layout.screens().count(), 1);
    }
}
