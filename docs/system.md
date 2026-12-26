# System integration

Feature-gated behind `system`. The native desktop capabilities almost every app
needs — file dialogs, opening things in the OS, the clipboard, notifications,
and standard paths — exposed to the frontend through `@elyra/runtime`.

```toml
elyra = { …, features = ["system"] }
```

No Rust wiring is required: enabling the feature adds the shell's `/__sys/*`
endpoints. Everything is driven from the frontend.

## Frontend API (`@elyra/runtime`)

```ts
import { askToNotify, dialog, shell, clipboard, notify, notifyPermission, paths } from "@elyra/runtime";

// File dialogs — resolve to ChosenFiles: { id, path, name, kind }.
const files = await dialog.open({
  title: "Choose images",
  multiple: true,
  filters: [{ name: "Images", extensions: ["png", "jpg", "webp"] }],
});
const dir = await dialog.open({ directory: true });        // ChosenFile[], kind "folder"
const target = await dialog.save({ defaultName: "export.json" }); // ChosenFile | null

// Open a URL or path with the OS default handler.
await shell.openExternal("https://elyracode.com/framework");

// Clipboard: text, and an image from PNG bytes (RFC 0060).
await clipboard.writeText("copied!");
const text = await clipboard.readText();
await clipboard.writeImage(pngBytes);

// Save what the page made where the user chooses: the save dialog, then the
// write (RFC 0060). The path, or null if they cancelled.
const path = await files.save(csvText, { defaultName: "report.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });

// OS notification.
await notify("Done", "Your export finished.");

// Ask to show them, when it's clear what for: "granted" or "denied".
await askToNotify();
await notifyPermission(); // the same without asking, or "undecided"

// Standard OS directories + the running executable.
const p = await paths(); // { home, config, data, cache, downloads, temp, exe }
```

`dialog.open` always returns an array (empty when cancelled); pass
`multiple: false` (the default) and read `[0]`. `dialog.save` returns the
file or `null`.

`files.save` takes bytes, a `Blob` or text (as UTF-8), and writes only to the
file just chosen in its save dialog, once: the shell's `file.write` refuses
any other grant, an open file's among them, and a second write. An image on
the clipboard is decoded from the PNG in the shell (on Linux, Wayland too).

## A file the user chose

What a dialog returns, and what [`onFileDrop`](windows.md) hands over, is a
`ChosenFile`: `{ id, path, name, kind }`. Pass it to a command as it is, and
take it as `elyra::files::ChosenFile`:

```rust
use elyra::files::ChosenFile;

#[command]
async fn import_notes(ctx: Ctx, file: ChosenFile) -> elyra::Result<usize> {
    let text = std::fs::read_to_string(file.path())
        .map_err(|e| elyra::Error::Command(format!("{}: {e}", file.name())))?;
    // …
}
```

```ts
const [file] = await dialog.open({ filters: [{ name: "Markdown", extensions: ["md"] }] });
if (file) await commands.importNotes({ file });
```

The shell grants each file the user picks or drops for the rest of the run,
and the command's argument is decoded from that grant's `id` alone. So the
frontend can't make a command read a path the user didn't choose: a made-up
`id` or a bare path doesn't decode, and a `path` the frontend changed is
ignored. That holds even if a script in the page is compromised.

`kind` says how it was chosen, which is what the file is for: `open` (picked
or dropped, to read), `save` (picked in a save dialog, to write), `folder`
(a new file may be written in it) or `document` (opened from the OS with the
app, to read and save back: see [opening documents](documents.md)).
`FileChoice::readable()` and `writable()` say which a kind allows. Rust code may grant its own files with
`ChosenFile::from_path(..)`, `ChosenFile::for_saving(..)` and
`ChosenFile::folder(..)`, which is also how a test stands in for the user.
A `ChosenFile` works wherever a path does (`AsRef<Path>`), such as
`Http::attach(..)`.

## Rust API

The same operations are available directly (e.g. from a `#[command]`) via the
[`system`](../framework/src/system.rs) module:

```rust
use elyra::system;

let picked = system::open_dialog(system::OpenDialog { multiple: true, ..Default::default() }).await;
system::open_external("https://example.com")?;
system::clipboard_write("hi")?;
let text = system::clipboard_read()?;
system::notify(system::Notification { title: "Hi".into(), body: None })?;
let paths = system::paths();
```

In an app, the frontend's `notify(..)` goes through the container's
`Notifier`, so a test swaps in `Notifier::fake()` and asserts on what was
shown instead of filling the machine's notification center. Laravel's
notifications use it too ([backend](backend.md#laravels-notifications)).

## Asking to notify

macOS shows an app's notifications only when the user has said yes, and asks
them once. Ask when it's clear what for, such as when they choose to follow
something: `askToNotify()` in the page, `Notifier::ask()` in Rust. It resolves
when they answer. After that it's what they said then, or have set since in
System Settings. macOS doesn't put the question for an app run from a
temporary folder: that's `undecided`, and a warning in the log. If they quit
the app without answering, macOS says `denied` from then on, until they allow
it in System Settings.

An app that doesn't ask has the question put with its first notification. That
one waits for the answer, and is shown when they've said yes.

On Linux and Windows, and in an app that isn't bundled, there's no such
question: the answer is `granted`. In a test,
`Notifier::fake().with_permission(Permission::Denied)` is a user who has said
no, and `asked()` says whether the app asked.

## What a clicked notification was about

A click brings the app forward. To open what the notification is about, say
what that is, an id or a path of at most 512 bytes, and listen in the page:

```ts
import { notify, onNotifyClicked } from "@elyra/runtime";

await notify("Invoice paid", "Ada Ltd", { about: "invoice:2041" });

onNotifyClicked((about) => open(about));
```

In Rust: `ctx.get::<Notifier>().show_about(&ctx, shown, "invoice:2041")`.

In a bundled app on macOS that holds after the app has quit: a click on the
notification in Notification Center starts the app, and `onNotifyClicked` hears
it as soon as the page listens. What it's about may be gone by then, and data
the page needs may not have come yet. On Linux and Windows, and in an app that
isn't bundled, a click is heard while the app runs.

A click from before the page listened goes to the main window, once. Later ones
go to every window that listens. In a test, `Notifier::fake().click(0)` clicks.

## `shell.openExternal` is policy-gated

"Open with the OS default handler" must not become "run this program", so the
shell validates the target before handing it over:

- **Allowed schemes:** `http`, `https`, `mailto`. Widen with
  `App::allow_open_schemes(["slack", "zoommtg"])`.
- **`file:` URLs** are refused — pass an absolute path instead.
- **Paths** must be absolute and exist, and anything executable is refused
  (`.exe`, `.sh`, `.app`, `.desktop`, `.jar`, … anywhere in the path). Disable
  path opening entirely with `App::deny_open_paths()`.

A blocked call rejects with a `… is not allowed by policy` message rather than
silently doing nothing.

A file opened for editing in its own app (`Backend::edit`, [RFC
0038](proposals/0038-edit-externally.md)) isn't opened through
`shell.openExternal`: the page names an editing by its id, never a path, and
the shell opens only files it downloaded into its own folder. Their names
are checked against the same executables, and against the kinds that open
something else (`.lnk`, `.url`, `.webloc`, `.html`, `.svg`, …). See
[the backend](backend.md#edit-it-in-its-own-app). See [`elyra::security`] for the full policy surface.

[`elyra::security`]: https://docs.rs/elyra/latest/elyra/security/index.html

## Notes & platform caveats

- **File dialogs** use `rfd`'s async API, which marshals to the platform's main
  thread internally, so they are safe to call from Elyra's tokio-driven IPC.
- **Notifications** on macOS are only delivered from a **bundled** app (one with
  a bundle identifier); un-bundled `cargo run` may show nothing.
- **Notifications** on Windows are shown as the app, with its name and its
  [`App::icon`](windows.md#the-apps-icon), under its AppUserModelID:
  `App::identifier("com.example.notes")`, as `[bundle] identifier`, or one
  made of the app's name when it isn't set. The app writes it under
  `HKCU\Software\Classes\AppUserModelId\<id>` at each start, its icon as a
  PNG beside its settings, and the installer's uninstaller removes the key
  ([RFC 0030](proposals/0030-windows-app-identity.md)). Before 0.44 they
  were shown as PowerShell's.
- **Linux** builds of the `system` feature need GTK + a clipboard backend
  (`libgtk-3-dev`, X11/Wayland libs) present at build time, like any native
  dialog/clipboard stack.
- Errors (e.g. a clipboard failure) reject the returned promise.

## Related

- [Frontend runtime](frontend-runtime.md) · [Windows](windows.md) · [Tray](tray.md)
