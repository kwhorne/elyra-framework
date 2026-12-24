# Upgrading

Elyra is before 1.0, so a minor release may change an API or a default. Each
release says what to do about it in an **Upgrading** note in the
[CHANGELOG](../CHANGELOG.md). One command moves the app and prints the notes
for every release in between.

## With a coding agent

With [`rata ai:install`](ai-agents.md) done (a new app has it), ask:

```text
Upgrade Elyra to the newest release.
```

The `elyra-upgrading` skill has the agent read the notes of every release in
between (the `upgrade_notes` tool), search the app for what they name, move
the versions, make the changes and run the checks. It then says what
applied, and what it couldn't check.

An app without the skill gets it with `rata ai:install`. That also adds the
others, and leaves alone what isn't rata's.

## By hand

```bash
# 1. The rata of the release you're moving to: codegen and checks come with it.
cargo install --git https://github.com/kwhorne/elyra-framework --tag v<version> ratatosk --force

# 2. What would move, and what each release asks and changed. Nothing is
#    changed. A plan to a lower version means rata is old: do 1 first.
rata upgrade --dry-run

# 3. Move the crates, the npm packages, the Laravel package and the locks.
rata upgrade

# 4. The bindings, and whether the parts agree.
rata codegen
cargo test
rata check
```

[`rata upgrade`](cli.md#rata-upgrade) says what it moves and what it leaves
alone. It also refreshes the guidelines and skills `rata ai:install` wrote.

Read the notes from the oldest release to the newest: a later one may build
on an earlier one. Nothing has to be done version by version, though: an
app can go from any release to the newest in one step.

## When Cargo can't select a version

```text
error: failed to select a version for `gtk-sys`
```

The app names a crate Elyra also uses (`tao`, `wry`, `muda`, `tray-icon`,
`rfd`, `gtk`, `serde_json`, …) at a version that no longer fits. Move it to
the version the note gives, or remove it if the app doesn't use it itself.

Changing the `tag` by hand also takes `cargo update -p elyra`: without it,
the lock keeps versions the new release may not accept.

## What isn't upgraded

- **Files rata generated** (`make:resource`, `make:ui`, …) are the app's own.
  A newer template doesn't change them.
- **A `path` or `file:` dependency**, a checkout of the framework.
- **The Laravel half**, unless `[check] backend` in `elyra.toml` names its
  folder. Without it, check the package's clone out at the release and run
  `composer update elyracode/elyra-backend`.
- **A published `config/elyra.php`** on the Laravel side keeps its old
  values. Compare it with the package's when a note mentions it.

## Related

- [Ratatosk CLI](cli.md#rata-upgrade) · [Coding agents](ai-agents.md)
- [CHANGELOG](../CHANGELOG.md)
