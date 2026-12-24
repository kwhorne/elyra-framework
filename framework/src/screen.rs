//! The screens there are, and where on them a window goes (RFC 0113).
//!
//! A place is said per screen: which one, and how far from its top left
//! corner, in logical pixels. One plane across every screen has no such
//! answer: on Windows two screens of different scale share physical pixels
//! only, on macOS points only. The arithmetic is here, and pure, so it's
//! tested on every platform; the event loop (`shell::webview`) asks the OS.
//!
//! ```ignore
//! WindowConfig::new("audience").place(Placement::other().fill())
//! ```

use serde::{Deserialize, Serialize};

use crate::popover::{Rect, Screen as Bounds, Space};

const PRIMARY: &str = "primary";
const OTHER: &str = "other";
const CURSOR: &str = "cursor";

/// A screen, as [`Windows::screens`](crate::Windows::screens) and
/// `appWindow.screens()` tell of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Screen {
    /// What [`Placement::on`] takes. The OS's own name for it, the same from
    /// one run to the next as far as the OS keeps it.
    pub id: String,
    /// For a person to read: "Built-in Retina Display". On Windows it's the
    /// device's name (`\\.\DISPLAY1`).
    pub name: String,
    /// The one with the menu bar, or the main one in the OS's settings.
    pub primary: bool,
    /// The one the window asked about is on.
    pub current: bool,
    /// All of it, in logical pixels, the menu bar and taskbar included.
    pub width: f64,
    pub height: f64,
    /// Physical pixels to a logical one: 2 on a Retina screen.
    pub scale: f64,
}

/// Where a window goes: on which screen, and where on it. Centered unless
/// [`at`](Self::at) or [`fill`](Self::fill) says otherwise.
///
/// It's kept inside the screen when it fits there. A screen that's gone
/// (unplugged since [`on`](Self::on) was given its id) is the primary one.
/// Under Wayland an app can't place its windows, and the compositor does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct Placement {
    /// A screen's id, or `primary`, `other` or `cursor`; none is the one the
    /// window is on.
    screen: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    fill: bool,
}

impl Placement {
    fn screen(screen: &str) -> Self {
        Self {
            screen: Some(screen.to_owned()),
            ..Self::default()
        }
    }

    /// On the screen the window is on; for a new one, the screen of the
    /// window with the focus, else the primary one.
    pub fn here() -> Self {
        Self::default()
    }

    /// On the primary screen.
    pub fn primary() -> Self {
        Self::screen(PRIMARY)
    }

    /// On another screen than [`here`](Self::here): the projector, say. With
    /// one screen, on that.
    pub fn other() -> Self {
        Self::screen(OTHER)
    }

    /// On the screen the mouse pointer is on.
    pub fn under_cursor() -> Self {
        Self::screen(CURSOR)
    }

    /// On the screen with this [`id`](Screen::id).
    pub fn on(id: impl Into<String>) -> Self {
        Self::screen(&id.into())
    }

    /// Its top left corner this far from the screen's, in logical pixels.
    pub fn at(mut self, x: f64, y: f64) -> Self {
        (self.x, self.y, self.fill) = (Some(x), Some(y), false);
        self
    }

    /// Over the whole screen, the title bar included. It's still an ordinary
    /// window: on macOS one with a title bar stays below the menu bar.
    pub fn fill(mut self) -> Self {
        (self.x, self.y, self.fill) = (None, None, true);
        self
    }
}

/// The screens, and where the window asked about is on them.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Screens {
    pub screens: Vec<Screen>,
    /// Goes back to [`Windows::place`](crate::Windows::place) as it is.
    pub placement: Option<Placement>,
}

/// A screen as the OS has it: `on` in tao's pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Native {
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub on: Bounds,
}

/// Where a window ends up: its outer top left corner in `space`, and its
/// outer size in logical pixels when that changes too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub x: f64,
    pub y: f64,
    pub size: Option<(f64, f64)>,
}

/// How many of `space`'s units a logical pixel is on `screen`.
fn unit(space: Space, screen: &Native) -> f64 {
    match space {
        Space::Physical => screen.on.scale,
        Space::Points => 1.0,
    }
}

/// Two screens of one model may share an id (Linux): the second is `…#2`.
pub(crate) fn distinct(screens: &mut [Native]) {
    for i in 1..screens.len() {
        let (before, rest) = screens.split_at_mut(i);
        let same = before
            .iter()
            .filter(|s| s.id == rest[0].id || s.id.starts_with(&format!("{}#", rest[0].id)))
            .count();
        if same > 0 {
            rest[0].id = format!("{}#{}", rest[0].id, same + 1);
        }
    }
}

fn primary(screens: &[Native]) -> usize {
    screens.iter().position(|s| s.primary).unwrap_or(0)
}

/// The screen most of `window` (in `space`) is on, if it's on any.
pub(crate) fn holding(space: Space, window: Rect, screens: &[Native]) -> Option<usize> {
    let shared = |s: &Native| {
        let b = space.screen(s.on);
        let wide = (window.x + window.width).min(b.x + b.width) - window.x.max(b.x);
        let high = (window.y + window.height).min(b.y + b.height) - window.y.max(b.y);
        wide.max(0.0) * high.max(0.0)
    };
    let (at, area) = screens
        .iter()
        .map(shared)
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (area > 0.0).then_some(at)
}

/// Where `placement` puts a window whose outer size is `outer` logical
/// pixels: `here` is the screen it's on, `cursor` where the pointer is in
/// `space`. `None` when the OS tells of no screen.
pub(crate) fn spot(
    placement: &Placement,
    outer: (f64, f64),
    space: Space,
    screens: &[Native],
    here: Option<usize>,
    cursor: Option<(f64, f64)>,
) -> Option<Spot> {
    let main = primary(screens);
    let here = here.unwrap_or(main);
    let at = match placement.screen.as_deref() {
        None => here,
        Some(PRIMARY) => main,
        // The primary one first, when the window isn't on it.
        Some(OTHER) if here != main => main,
        Some(OTHER) => (0..screens.len()).find(|i| *i != here).unwrap_or(here),
        Some(CURSOR) => cursor
            .and_then(|(x, y)| {
                screens.iter().position(|s| {
                    let b = space.screen(s.on);
                    x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height
                })
            })
            .unwrap_or(here),
        Some(id) => screens.iter().position(|s| s.id == id).unwrap_or(main),
    };
    let screen = screens.get(at)?;
    let bounds = space.screen(screen.on);
    let unit = unit(space, screen);
    let room = (bounds.width / unit, bounds.height / unit);
    if placement.fill {
        return Some(Spot {
            x: bounds.x,
            y: bounds.y,
            size: Some(room),
        });
    }
    // Inside when it fits, else from the edge, where its title bar is.
    let along = |asked: Option<f64>, size: f64, room: f64| {
        let free = (room - size).max(0.0);
        let at = asked.filter(|v| v.is_finite()).unwrap_or(free / 2.0);
        at.clamp(0.0, free)
    };
    Some(Spot {
        x: bounds.x + along(placement.x, outer.0, room.0) * unit,
        y: bounds.y + along(placement.y, outer.1, room.1) * unit,
        size: None,
    })
}

/// What the app is told: the screens, and where `window` (its outer rect in
/// `space`) is on them.
pub(crate) fn describe(space: Space, window: Option<Rect>, screens: &[Native]) -> Screens {
    let on = window.and_then(|w| holding(space, w, screens));
    let placement = window.zip(on).map(|(w, on)| {
        let bounds = space.screen(screens[on].on);
        let unit = unit(space, &screens[on]);
        Placement::on(&screens[on].id).at((w.x - bounds.x) / unit, (w.y - bounds.y) / unit)
    });
    Screens {
        screens: screens
            .iter()
            .enumerate()
            .map(|(i, s)| Screen {
                id: s.id.clone(),
                name: s.name.clone(),
                primary: s.primary,
                current: on == Some(i),
                width: s.on.bounds.width / s.on.scale,
                height: s.on.bounds.height / s.on.scale,
                scale: s.on.scale,
            })
            .collect(),
        placement,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn native(id: &str, primary: bool, at: (f64, f64), size: (f64, f64), scale: f64) -> Native {
        Native {
            id: id.into(),
            name: id.to_uppercase(),
            primary,
            on: Bounds {
                bounds: Rect {
                    x: at.0,
                    y: at.1,
                    width: size.0,
                    height: size.1,
                },
                scale,
            },
        }
    }

    /// Windows: a laptop at 200 % and, to its right, a projector at 100 %.
    fn physical() -> Vec<Native> {
        vec![
            native("laptop", true, (0.0, 0.0), (2880.0, 1800.0), 2.0),
            native("projector", false, (2880.0, 0.0), (1920.0, 1080.0), 1.0),
        ]
    }

    /// macOS: the same two, as tao has them, each in its points times its own
    /// scale; the projector is left of the laptop.
    fn points() -> Vec<Native> {
        vec![
            native("laptop", true, (0.0, 0.0), (2880.0, 1800.0), 2.0),
            native("projector", false, (-1920.0, 0.0), (1920.0, 1080.0), 1.0),
        ]
    }

    fn put(p: Placement, space: Space, screens: &[Native], here: Option<usize>) -> (f64, f64) {
        let s = spot(&p, (400.0, 300.0), space, screens, here, None).unwrap();
        assert_eq!(s.size, None);
        (s.x, s.y)
    }

    #[test]
    fn centered_on_the_screen_it_names_in_that_screens_pixels() {
        let win = physical();
        let phys = Space::Physical;
        // 1440 × 900 logical: 520 and 300 of them, times two.
        assert_eq!(put(Placement::primary(), phys, &win, None), (1040.0, 600.0));
        assert_eq!(
            put(Placement::on("projector"), phys, &win, None),
            (2880.0 + 760.0, 390.0)
        );
        let mac = points();
        assert_eq!(
            put(Placement::primary(), Space::Points, &mac, None),
            (520.0, 300.0)
        );
        assert_eq!(
            put(Placement::on("projector"), Space::Points, &mac, None),
            (-1920.0 + 760.0, 390.0)
        );
    }

    #[test]
    fn other_is_the_screen_the_window_isnt_on() {
        let win = physical();
        let at = |here| put(Placement::other().at(0.0, 0.0), Space::Physical, &win, here).0;
        assert_eq!(at(None), 2880.0);
        assert_eq!(at(Some(0)), 2880.0);
        assert_eq!(at(Some(1)), 0.0);
        // With one screen there's no other.
        let one = &win[..1];
        assert_eq!(
            put(Placement::other().at(0.0, 0.0), Space::Physical, one, None).0,
            0.0
        );
    }

    #[test]
    fn a_place_is_kept_inside_and_a_screen_thats_gone_is_the_primary() {
        let win = physical();
        let phys = Space::Physical;
        assert_eq!(
            put(
                Placement::on("projector").at(5000.0, -40.0),
                phys,
                &win,
                None
            ),
            (2880.0 + 1520.0, 0.0)
        );
        assert_eq!(
            put(
                Placement::on("unplugged").at(10.0, 20.0),
                phys,
                &win,
                Some(1)
            ),
            (20.0, 40.0)
        );
        assert_eq!(
            put(Placement::here().at(f64::NAN, 0.0), phys, &win, Some(0)),
            (1040.0, 0.0)
        );
        // Bigger than the screen: from its corner, so the title bar is there.
        let big = spot(&Placement::here(), (9000.0, 9000.0), phys, &win, None, None).unwrap();
        assert_eq!((big.x, big.y), (0.0, 0.0));
        assert_eq!(
            spot(&Placement::here(), (1.0, 1.0), phys, &[], None, None),
            None
        );
    }

    #[test]
    fn filling_takes_the_screens_logical_size() {
        let win = physical();
        let s = spot(
            &Placement::primary().at(9.0, 9.0).fill(),
            (400.0, 300.0),
            Space::Physical,
            &win,
            Some(1),
            None,
        );
        assert_eq!(
            s,
            Some(Spot {
                x: 0.0,
                y: 0.0,
                size: Some((1440.0, 900.0))
            })
        );
    }

    #[test]
    fn under_the_cursor_or_where_it_is_when_nobody_knows() {
        let win = physical();
        let at = |cursor| {
            let p = Placement::under_cursor().at(0.0, 0.0);
            spot(&p, (1.0, 1.0), Space::Physical, &win, Some(0), cursor)
                .unwrap()
                .x
        };
        assert_eq!(at(Some((3000.0, 10.0))), 2880.0);
        assert_eq!(at(None), 0.0);
    }

    #[test]
    fn where_a_window_is_goes_back_as_a_placement() {
        for (space, screens) in [(Space::Physical, physical()), (Space::Points, points())] {
            for id in ["laptop", "projector"] {
                let asked = Placement::on(id).at(30.0, 50.0);
                let s = spot(&asked, (400.0, 300.0), space, &screens, None, None).unwrap();
                let on = screens.iter().find(|s| s.id == id).unwrap();
                let rect = Rect {
                    x: s.x,
                    y: s.y,
                    width: 400.0 * unit(space, on),
                    height: 300.0 * unit(space, on),
                };
                let told = describe(space, Some(rect), &screens);
                assert_eq!(told.placement, Some(asked));
                let current: Vec<_> = told.screens.iter().filter(|s| s.current).collect();
                assert_eq!(current.len(), 1);
                assert_eq!(current[0].id, id);
            }
        }
        let told = describe(Space::Points, None, &points());
        assert_eq!(told.placement, None);
        assert_eq!(
            (told.screens[0].width, told.screens[0].height),
            (1440.0, 900.0)
        );
    }

    #[test]
    fn two_screens_of_one_model_have_ids_of_their_own() {
        let mut same: Vec<Native> = (0..3)
            .map(|i| native("DELL", i == 0, (0.0, 0.0), (1.0, 1.0), 1.0))
            .collect();
        distinct(&mut same);
        let ids: Vec<_> = same.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["DELL", "DELL#2", "DELL#3"]);
    }

    #[test]
    fn the_page_says_only_what_it_means() {
        let some: Placement = serde_json::from_str(r#"{"screen":"other","fill":true}"#).unwrap();
        assert_eq!(some, Placement::other().fill());
        let none: Placement = serde_json::from_str("{}").unwrap();
        assert_eq!(none, Placement::here());
    }
}
