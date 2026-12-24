# Application menu

Define custom submenus with [`Menu`](../framework/src/menu.rs) / `Submenu` and
pass them to `App::menu`. They're appended after the standard app + Edit menus,
and clicking an item emits the `elyra:menu` event carrying the item id.

```rust
use elyra::{App, Menu, Submenu};

App::new()
    .title("MyApp")
    .menu(
        Menu::new()
            .submenu(
                Submenu::new("File")
                    .item_accel("file.new", "New", "CmdOrCtrl+N")
                    .item_accel("file.save", "Save", "CmdOrCtrl+S")
                    .separator()
                    .item("file.export", "Export…"),
            )
            .submenu(
                Submenu::new("View")
                    .item_accel("view.reload", "Reload", "CmdOrCtrl+R"),
            ),
    )
    .run()
```

Handle clicks on the frontend:

```ts
import { onMenu } from "@elyra/runtime";

onMenu((id) => {
  switch (id) {
    case "file.new": /* … */ break;
    case "file.export": /* … */ break;
  }
});
```

Accelerators use the same syntax as [global shortcuts](shortcuts.md)
(`CmdOrCtrl+S`, `Shift+Alt+F`, …).

## Items that change

A document app's menu follows the document: Save greyed out with nothing to
save, a check mark on Track changes
([RFC 0055](proposals/0055-menus-that-change.md)).

```rust
use elyra::{Item, Menu, Platform, Submenu, SystemItem};

Menu::new()
    .submenu(
        Submenu::new("Document")
            .entry(Item::new("doc.save", "Save").accelerator("CmdOrCtrl+S").enabled(false))
            .check("doc.track", "Track changes", false)
            .submenu(Submenu::new("Zoom").item("zoom.in", "Zoom In").item("zoom.out", "Zoom Out"))
            .separator()
            .entry(Item::new("doc.close", "Close").only(Platform::WINDOWS | Platform::LINUX)),
    )
```

```ts
import { menu, onMenu } from "@elyra/runtime";

onMenu((id) => run(id));
menu.set("doc.save", { enabled: dirty });
menu.set("doc.track", { checked: tracking });
menu.set("doc.save", { label: "Save Draft" });
await menu.state("doc.track"); // { enabled, checked, label }
```

- **Check items** (`.check(id, label, checked)`) say their id when
  clicked, as any item does. **The mark doesn't flip by itself**: the app
  sets it from its own state, so it never shows a change the app refused.
- **State at runtime**: `enabled`, `checked` and `label` by id, from the page
  (`menu.set`) or from Rust (`ctx.get::<AppMenu>().set(id, MenuState { .. })`),
  on every window's menu bar at once. A window opened later starts with
  the state as it is.
- **A submenu's title** changes the same way once the submenu
  [has an id](#titles-that-change).
- **The platform's own items** (`SystemItem`): `Undo`, `Redo`, `Cut`,
  `Copy`, `Paste`, `SelectAll`, `Minimize`, `Fullscreen`, `CloseWindow`,
  and on macOS `Hide`, `HideOthers`, `ShowAll`, `Services`. Cut, Copy and
  Paste have to be these: a menu click isn't a user gesture, so the page
  can't copy on its behalf. `Undo` and `Redo` drive the webview's own undo,
  which knows nothing of an app's document model: an app with its own
  history has [an Edit menu of its own](#an-edit-menu-of-your-own).
- **`SystemItem::Print`** ("Print…", ⌘P / Ctrl+P) asks the window in
  front to print: the page's `onPrint` handler says what, else the window
  prints ([printing](printing.md)). Only in a menu that adds it.
- **`SystemItem::Shortcuts`** ("Keyboard Shortcuts") shows the window in
  front's sheet of keys ([the keys, shown](components.md#the-keys-shown)).
  The default Help menu has it; an app with its own menu adds it where it
  wants it. It has no accelerator: the page's ⌘/ opens the sheet.
- **Submenus nest**, and an item or a submenu can be for some platforms
  alone (`.only(Platform::MAC_OS)`).
- **An id used twice**, by items or submenus, or an item or submenu with no label, stops the app
  at start with the other [configuration problems](configuration.md#the-apps-configuration-checked-at-start).
- **`Capability::Menu`** covers `/__menu/*`, granted by default: it changes
  how the app's own menu looks, and a click still only says an id. A
  [read-only window](windows.md#only-reading) can read the state, not
  change it.

## Titles that change

Give a submenu an id, and its title changes while the app runs, as an
item's label does:

```rust
Submenu::new("File").id("file").item("file.new", "New")
```

```ts
menu.set("file", { label: "Fil" });
menu.set("file.new", { label: "Ny" });
```

That's what an app that changes language without a restart needs. The
framework's own menus and `SystemItem`s
[follow the language by themselves](i18n.md); the app's are the app's to
translate, so set them when the locale changes:

```svelte
<script>
  import { menu, t } from "@elyra/runtime";

  // Every id in App::menu, and its key in the catalog.
  const labels = { file: "menu.file", "file.new": "menu.new" };
  $effect(() => {
    for (const [id, key] of Object.entries(labels)) menu.set(id, { label: $t(key) });
  });
</script>
```

- **`enabled: false`** greys out the whole submenu. `checked` is ignored.
- **A submenu without an id** keeps the title it was built with.
- **Clicking a title says nothing**: `onMenu` hears of items alone.
- Ids are shared with the items, so each needs its own.

## An Edit menu of your own

On macOS every app gets an Edit menu, since the menu is what brings ⌘C and
⌘V to a text field. Its Undo knows only text. An app that can undo a change
to its document has its own Edit menu, and says that it replaces the
framework's:

```rust
Submenu::new("Edit")
    .replaces_edit()
    .item_accel("edit.undo", "Undo", "CmdOrCtrl+Z")
    .item_accel("edit.redo", "Redo", "CmdOrCtrl+Shift+Z")
    .separator()
    .system(SystemItem::Cut)
    .system(SystemItem::Copy)
    .system(SystemItem::Paste)
    .system(SystemItem::SelectAll)
```

The app's Undo now gets ⌘Z in a text field too, so ask where the focus is:

```ts
onMenu((id) => {
  if (id !== "edit.undo") return;
  const field = document.activeElement?.closest("input, textarea, [contenteditable]");
  if (field) document.execCommand("undo"); // what was typed
  else undoInTheDocument();
});
```

- **It stands where the app puts it** among its submenus, after the app's
  own menu. Put it after File, as Mac users expect.
- **Cut, Copy, Paste and Select All have to be in it.** Without one of them
  its key does nothing in a text field on macOS, so the app stops at start
  and says which is missing.
- **Without `replaces_edit()`** a submenu called Edit is one more menu, next
  to the framework's. On Windows and Linux there's none to replace: add
  `.only(Platform::MAC_OS)` if the app wants it on macOS alone.

## Platform support

| Platform | How it renders |
|---|---|
| macOS | the application menu bar, alongside the built-in app menu, the Edit menu (unless the app [has its own](#an-edit-menu-of-your-own)) and the [About](about.md) item |
| Windows | a per-window menu bar (`init_for_hwnd`), plus a `Help ▸ About <App>` item |
| Linux | a per-window GTK menu bar, plus a `Help ▸ About <App>` item |

Item clicks arrive on `elyra:menu` on every platform. The macOS Edit menu (which is
what makes ⌘C/⌘V/⌘X reach the webview) is macOS-only by nature; elsewhere the
clipboard shortcuts are handled by the platform itself.

## Related

- [Global shortcuts](shortcuts.md) · [System tray](tray.md) · [Windows](windows.md)
