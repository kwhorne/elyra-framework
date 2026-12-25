# Getting started

## Prerequisites

- **Rust** (stable, 1.94+) and Cargo — the floor comes from sqlx 0.9.
- **Node.js** 20.19+ or 22.12+ (Vite 8's floor) and npm — for the Svelte frontend.
- macOS is the primary target today (tao/wry use system WebKit). Linux and
  Windows compile and are covered by CI, but are less exercised in practice.
  CI also opens the example app's window and drives it on Linux (under
  Xvfb, since 0.38), on Windows (WebView2, since 0.38.1) and on macOS
  (WKWebView, since 0.40.1), built and under `rata dev` (since 0.38.2).
- **Linux build dependencies**: WebKitGTK 2.40 or newer (Ubuntu 22.04 and
  later, Debian 12) and GTK 3. On Debian/Ubuntu:

  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libssl-dev pkg-config
  # plus libayatana-appindicator3-dev for the `tray` feature
  # and libdbus-1-dev for `system` (notifications)
  # and libasound2-dev for `microphone`
  ```

## Scaffold a project

```bash
rata new myapp                 # or: rata new myapp --elyra ./path/to/framework
cd myapp
```

This generates a self-contained workspace:

```
myapp/
├── Cargo.toml          # bin crate `myapp`, its own [workspace]
├── elyra.toml          # Ratatosk project descriptor
├── AGENTS.md, CLAUDE.md, .mcp.json, .agents/, .claude/
│                       # for coding agents (`--no-agents` leaves them out)
├── src/main.rs         # commands + App
└── app/                # Vite + Svelte 5 frontend
    ├── package.json
    ├── vite.config.js
    ├── index.html
    └── src/
        ├── main.js
        ├── App.svelte
        ├── app.css     # the app's styles, on @elyra/ui's tokens
        └── theme.js    # auto / light / dark switching
```

### Default theme

New projects ship a **default theme** — the Tokyo Night palette (the same colors
as Grove / Elyra Conductor), as `@elyra/ui`'s design tokens: `--elyra-*` CSS
variables in `@elyra/ui/tokens.css`, which `main.js` imports before `app.css`
([RFC 0012](proposals/0012-elyra-ui.md)). It's **dark by default**, with a light
variant via `[data-theme="light"]`, and `theme.js` provides `auto` / `light` /
`dark` switching (persisted to `localStorage`; `auto` follows the OS). The
starter `App.svelte` includes a theme toggle. Override any token in `app.css`
to make it your own:

```css
:root { --elyra-accent: #fb923c; }
:root[data-theme="light"] { --elyra-accent: #c2410c; }
```

The runtime's dialogs, toasts, ⌘K palette and assistant panel read the same
tokens, so they follow. Build screens from [`@elyra/ui`](ui.md)'s components
(`Button`, `Form`, `Field`, `Table`, `Modal`, …); `rata make:resource --view`
generates them that way. The names used before 0.21 (`--bg`, `--panel`,
`--text-dim`, …) are kept as aliases for one release.

> By default the generated project depends on the matching **tagged GitHub
> release** — `elyra = { git = "…", tag = "v0.77.0" }` for Rust, and the
> `@elyra/runtime` and `@elyra/ui` tarballs attached to that release for the
> frontend. Elyra isn't
> published to crates.io or npm; see [releasing](releasing.md).
>
> `rata upgrade` later moves all of them, and the Laravel package, to a new
> release at once ([CLI](cli.md#rata-upgrade)).
>
> `--elyra <path>` instead points the generated `Cargo.toml` at a local checkout
> and wires `@elyra/runtime` and `@elyra/ui` to its sibling `runtime/` and `ui/`
> via `file:` dependencies,
> so both `cargo` and `npm install` work offline. Use it when developing the
> framework itself. The link resolves to the checkout's built `runtime/dist/`,
> so build it once first — `(cd runtime && npm ci && npm run build)` — or the
> frontend build fails to resolve `@elyra/runtime`. `rata new` reminds you when
> it's missing.

## Run it

```bash
cd app && npm install && npm run build && cd ..   # build the frontend once
rata codegen                                       # generate typed bindings
cargo run                                          # launch the window
```

Or during development, with Vite HMR:

```bash
rata dev
```

The Rust binary embeds the built frontend (`rust-embed`) and serves it from
memory over the `elyra://localhost` custom protocol, with an `ETag` per asset so
reloads are cheap. Before you've built the frontend, the shell serves a built-in
fallback page so `cargo run` works alone.

Everything under `elyra://localhost/__*` (commands, events, the facades) is gated
by a per-run IPC token that the shell injects into the webview.
`@elyra/runtime` attaches it for you — if you hand-roll a `fetch`, read
[security](security.md) first.

## A first command

`src/main.rs`:

```rust
use elyra::{command, commands, App, Ctx};

#[command]
async fn greet(_ctx: Ctx, name: String) -> String {
    format!("Hello, {name}!")
}

fn main() -> elyra::Result<()> {
    App::new()
        .title("myapp")
        .commands(commands![greet])
        .assets(elyra::asset_resolver::<Assets>())
        .run()
}
```

Frontend (`app/src/App.svelte`):

```svelte
<script>
  import { invoke } from "@elyra/runtime";
  let name = $state("world");
  let out = $state("");
</script>
<input bind:value={name} />
<button onclick={async () => (out = await invoke("greet", name))}>greet</button>
<p>{out}</p>
```

After `rata codegen` you also get a typed facade:

```ts
import { api } from "./bindings";
const out = await api.greet(name); // (name: string) => Promise<string>
```

## Next

- [Commands](commands.md) and [the container](container-and-providers.md).
- [Database](database.md) + [migrations](migrations.md) + [models](models.md).
- [Resources](resources.md) — `rata make:resource Customer --generate …` writes a
  working list, form and detail view, with the commands, tests and migration.
- [The CLI](cli.md) and [configuration](configuration.md) (`elyra.toml` + `Config`).
- [Testing](testing.md) — `TestApp` runs commands without a window.
- [Security](security.md) — capabilities, CSP, and what the frontend may reach.
