---
name: elyra-desktop
description: The desktop side of an Elyra Framework app — windows, app menu, tray and popover, global shortcuts, file dialogs, clipboard, notifications, printing and PDF, opening documents, settings, secrets, background jobs and schedules, autostart, sidecars, translations, bundling and auto-update. Use when a feature touches the OS or the window rather than a command or a screen.
---

# The desktop side

Find the thing here, add its feature, then read its guide with
`search_docs`: the builders have more than this table, and the names aren't
Tauri's or Electron's.

| For | In Rust | In the page (`@elyra/runtime`) | Feature |
| --- | --- | --- | --- |
| The main window | `App::title`, `size`, `min_size` | `appWindow` | |
| More windows | `App::window(WindowConfig::new("label")..)`, `ctx.get::<Windows>().open(..)` | `appWindow` | |
| Which screen, and where | `App::place`, `WindowConfig::place(Placement::other().fill())`, `Windows::place`, `Windows::screens(..).await` | `appWindow.place`, `appWindow.screens` | |
| A see-through window | `App::transparent(true)`, `WindowConfig::transparent(true)` | | |
| Files from outside | | `onFileDrop`, `onFileDrag` | |
| App menu | `App::menu(Menu::new().submenu(..))` | `onMenu`, `menu.set` | |
| Tray, popover | `App::tray(TrayConfig::new()..)`, `App::stay_in_tray()` | `channel("tray")` | `tray` |
| Global shortcuts | `App::global_shortcut("CmdOrCtrl+Shift+P")` | `onShortcut` | `shortcuts` |
| Dialogs, clipboard, open a URL | `elyra::system` | `dialog`, `files.save`, `clipboard`, `shell.openExternal` | `system` |
| Notifications | the `Notifier` | `notify` | `system` |
| Printing, PDF | `SystemItem::Print` in a menu | `print`, `onPrint`, `pdf` | |
| Settings | `ctx.get::<Store>()` | `store` | |
| Passwords, tokens | `Secrets` (never `Store`) | none, on purpose | `secrets` |
| Background work | `Queue`, `QueueProvider` (`.durable()` survives a restart) | `queue`, `onQueue` | |
| At a time | `Scheduler`, `SchedulerProvider` | | |
| Translations | `I18nProvider`, `Translator` | `$t`, `$tc` | |
| Another program | sidecars, refused to the page until granted | | `sidecar` |
| Launch at login | autostart | | `autostart` |
| New versions | `App::updater(UpdaterConfig::..)` | `checkForUpdate` | `updater` |

## What goes wrong

- **A file from the page is a `ChosenFile`, never a path string.** Dialogs
  and drops return one, and a command takes it as `elyra::files::ChosenFile`.
- **While a file is dragged, the page isn't told its name.** `onFileDrag`
  gives its kind and extension, then `null` when it's dropped or gone; the
  files come from `onFileDrop`.
- **Wayland doesn't let an app place its windows.**
- **Cut, Copy and Paste in a menu of your own are `SystemItem`s.** A menu
  click isn't a user gesture, so the page can't do it for them.
- **An app with its own undo has its own Edit menu**:
  `Submenu::new("Edit").replaces_edit()`, with its Undo and Redo as items and
  Cut, Copy, Paste and SelectAll as `SystemItem`s. Without
  `replaces_edit()` macOS shows two Edit menus.
- **A check item doesn't flip by itself**: set it from the app's state.
- **A menu's title changes only if the submenu has an id**:
  `Submenu::new("File").id("file")`, then `menu.set("file", { label })`. The
  app's own menus don't follow the language by themselves.
- **A window with content the app didn't write** gets less:
  `.only_abilities([..])`, `.deny(Capability::..)`.
- **A shortcut can be taken** by another app: it's logged and skipped. Give
  the action a button or a menu item too.
- **The scheduler stops with the app.** For work that must happen, have it
  push a job on a durable queue.
- **Linux's tray sends no clicks**; the popover gets a menu item there.
- **`App::problems()`** lists a missing feature, an unreadable icon or a menu
  id used twice, and `run()` stops with them. Read them; don't work around.

Anything long goes on the queue or in an `async` command: the page stays
usable, and progress goes on a channel.

## Shipping it

`rata bundle` on each platform it ships for: `.app` and `.dmg`, `.deb` and
AppImage, `.exe` and its installer. Name, identifier, version and icon are in
`elyra.toml`'s `[bundle]`. Signing with the app's own certificates is a step
in its release pipeline. `search_docs` "rata bundle" and "auto-updater"
before touching signing or a release feed, and never write a private key
into the repository.

What the OS draws or decides (menus, tray, dialogs, shortcuts, printing,
installing an update) isn't in `cargo test`. Say what a person should try,
and on which platforms.
