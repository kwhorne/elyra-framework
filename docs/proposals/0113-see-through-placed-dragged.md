# RFC 0113 — See-through windows, a place per screen, and files on their way in

**Status:** implemented (2026-12-24) · **Target:** 0.76.0 · builds on [windows](../windows.md), [RFC 0009](0009-files.md), [RFC 0016](0016-window-capabilities.md) · see [Decisions](#decisions)

## Summary

```rust
App::new()
    .window(
        WindowConfig::new("audience")
            .path("audience")
            .place(Placement::other().fill()),      // the projector, all of it
    )
    .window(
        WindowConfig::new("timer")
            .decorations(false)
            .transparent(true)                      // what's behind shows
            .place(Placement::primary().at(40.0, 60.0)),
    )
```

```ts
const screens = await appWindow.screens();          // name, size, scale, primary, current
await appWindow.place({ screen: screens[1].id });   // centered there
const here = await appWindow.placement();           // keep it, and give it back to place()

onFileDrag((drag) => (over = drag !== null));       // while files are held over the window
```

## Motivation

A window could only open where the OS put it, always had a background, and
the page heard of a file when it had been dropped. So an app couldn't put
the audience's window on the projector or a timer on top of everything, and
a drop area couldn't light up when a file was on its way to it.

## Decisions

- **A place is a screen, and a point on it.** One plane across all screens
  would be simpler to say, and wrong: screens of different scale have only
  physical pixels in common on Windows, and only points on macOS. From a
  screen's own corner, in logical pixels, means the same everywhere.
- **A screen is named by what it is to the window** (`primary`, `other`,
  `cursor`) or by its id. Most apps want "the other one", and an id for it
  would have to be looked up first.
- **Never off every screen.** A place is kept inside the screen when the
  window fits, and a screen that's gone is the primary one. A placement can
  be stored and used a month later at another desk.
- **`fill` is an ordinary window the size of the screen**, not fullscreen:
  it's at once, without a space of its own on macOS, and other windows can
  be over it. `toggleFullscreen` after `place` is fullscreen on that screen.
- **`persist_window_state` goes before `App::place`.** The app says where
  the window opens the first time, the user where it opens after.
- **A see-through window's `html` and `body` have no background**, whatever
  the app's stylesheet says. The app's windows share it, and it gives `body`
  one: without this the option would do nothing until the app had found out
  why. The page paints what it wants inside.
- **Dragging tells what, not which.** A user may only be passing over the
  window on the way to another. The page hears that a PDF is over it, not
  its name or path, and nothing is granted: letting go is what chooses
  (RFC 0009). It's enough to light up a drop area, or say that it takes no
  folders.
- **Only the window under the pointer hears of it.** The drop itself still
  goes to every window, as before.
- **The end is one `null`**, dropped or gone. A page that shows a drop area
  while it has a drag can't be left showing it.

## What each OS does

| | See-through | Placing | Dragging |
| --- | --- | --- | --- |
| macOS | yes | yes; a title bar stays below the menu bar | yes |
| Windows | yes | yes | yes |
| Linux, X11 | with a compositor | yes | yes |
| Linux, Wayland | yes | **no**: the compositor places windows | yes |

Tried on macOS, in real windows on three screens of two scales. Compiled,
and not tried, on Windows and Linux.

On macOS the see-through webview is made with a WebKit setting Apple doesn't
document (`drawsBackground`, through wry), which the App Store's review may
have an opinion on.

## Not in this RFC

- The part of the screen the menu bar, Dock and taskbar leave free. tao
  doesn't tell.
- Clicks that go through the see-through parts to what's behind.
- Moving a window without a title bar by dragging in its page.
- An event when a screen is plugged in or out: ask `screens()` when it
  matters.
