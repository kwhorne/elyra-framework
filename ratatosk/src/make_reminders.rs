//! `rata make:reminders` (RFC 0095): the user's reminders in one place. It
//! writes the commands that read and change them (`reminders_index`,
//! `reminders_done`, `reminders_snooze`, `reminders_delete`) and an
//! `#/reminders` page with `<Reminders>`, each reminder linked to its
//! record's page. Locally the commands read `_elyra_reminders` (and the
//! app's `RemindersProvider` tells them when due); with `--backend` they ask
//! Laravel's `Route::elyraReminders()`. The files are the app's to change;
//! rata lists the folders in the registries.

use std::path::Path;

use crate::config::Config;
use crate::make_resource::names;
use crate::resource::{self, Layout};

pub fn make_reminders(cfg: &Config) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    run(cfg, &args)
}

#[derive(Debug)]
struct Options {
    force: bool,
    dry_run: bool,
    /// `--backend /api/elyra/reminders`: Laravel's `Route::elyraReminders()`.
    backend: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        force: false,
        dry_run: false,
        backend: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--force" => opts.force = true,
            "--dry-run" => opts.dry_run = true,
            "--backend" => {
                let path = args.next().filter(|p| p.starts_with('/')).ok_or(
                    "--backend takes the reminders' path, e.g. `--backend /api/elyra/reminders`",
                )?;
                opts.backend = Some(path.trim_end_matches('/').to_string());
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(opts)
}

/// A resource whose records have reminders.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    /// `invoices`: what a reminder's `model` is, and the pages' path.
    pub(crate) plural: String,
    /// `invoice`, for "invoice 2041".
    pub(crate) one: String,
    /// Whether it has a detail page to link a reminder to.
    pub(crate) page: bool,
}

/// The resources under `layout` whose commands set reminders
/// (`make:resource --remind`): the local ones, or with `backend` the ones
/// over Laravel.
fn kept(layout: &Layout, backend: bool) -> Vec<Kept> {
    let Ok(read) = std::fs::read_dir(&layout.rust) else {
        return Vec::new();
    };
    let mut dirs: Vec<_> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let Some(module) = dir.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        let commands = std::fs::read_to_string(dir.join("commands.rs")).unwrap_or_default();
        if commands.contains("get::<Backend>()") != backend {
            continue;
        }
        let ty: String = module
            .split('_')
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            })
            .collect();
        let n = names(&ty);
        if !commands.contains(&format!("pub async fn {}_remind(", n.plural)) {
            continue;
        }
        out.push(Kept {
            page: layout.js.join(&n.plural).join("Show.svelte").is_file(),
            one: n.human.clone(),
            plural: n.plural,
        });
    }
    out
}

fn run(cfg: &Config, args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let layout = Layout::new(&cfg.root, Path::new(&cfg.frontend_dir));
    let models = kept(&layout, opts.backend.is_some());
    if models.is_empty() {
        return Err(format!(
            "no {}resource has reminders: `rata make:resource <Model> --remind{}` first (RFC 0095)",
            if opts.backend.is_some() {
                "--backend "
            } else {
                ""
            },
            if opts.backend.is_some() {
                " --backend /api/<plural>"
            } else {
                ""
            },
        ));
    }
    let rust_dir = layout.rust.join("reminders");
    let js_dir = layout.js.join("reminders");
    for dir in [&rust_dir, &js_dir] {
        if dir.exists() && !opts.force {
            return Err(format!(
                "{} already exists — pass --force to regenerate it",
                dir.display()
            ));
        }
    }
    let files = [
        (rust_dir.join("mod.rs"), rust(opts.backend.as_deref())),
        (js_dir.join("index.js"), INDEX_JS.to_string()),
        (
            js_dir.join("Index.svelte"),
            page(&models, opts.backend.is_none()),
        ),
    ];
    if opts.dry_run {
        println!("Would write:");
        for (path, _) in &files {
            println!("  {}", path.display());
        }
        println!("  and the registries");
        return Ok(());
    }
    for (path, contents) in &files {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(path, contents).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("Wrote {}", path.display());
    }
    crate::make_resource::format(&[rust_dir.join("mod.rs")]);
    for path in resource::sync(&layout)? {
        println!("Updated {}", path.display());
    }

    let plurals: Vec<&str> = models.iter().map(|m| m.plural.as_str()).collect();
    println!(
        "\nCommands: reminders_index, reminders_done, reminders_snooze, reminders_delete — over {}",
        plurals.join(", ")
    );
    println!("Page: #/reminders, in the navigation.");
    match &opts.backend {
        Some(path) => println!(
            "\nOn the Laravel side (RFC 0095), inside `auth:sanctum`, answering `{path}`:\n\n  \
             Route::elyraReminders([...]);\n\n\
             with `ElyraBackend::reminders()` in a service provider's `boot`, and the scheduler\n\
             running (`elyra:reminders` every minute tells the ones due).\n\n\
             *Done* and *Snooze* in a reminder's notice in the OS (RFC 0104), on the `App`:\n\n  \
             .notification_actions(elyra::notifications::NotificationActions::reminders(\"{path}\"))"
        ),
        None => println!(
            "\nA reminder is told by the OS when it's due, with *Done* and *Snooze* (RFC 0104): add\n\n  \
             .provider(elyra::RemindersProvider::new())\n\n\
             to the App in main.rs."
        ),
    }
    Ok(())
}

/// `src/resources/reminders/mod.rs`: the commands, local or over Laravel.
pub(crate) fn rust(backend: Option<&str>) -> String {
    let head = "//! The user's reminders (RFC 0095) — generated by `rata make:reminders`, and\n\
                //! yours to change. rata lists it in `../mod.rs`.\n\n";
    let tail = "pub fn commands() -> Vec<Box<dyn elyra::Command>> {\n    \
                elyra::commands![\n        reminders_index,\n        reminders_done,\n        \
                reminders_snooze,\n        reminders_delete\n    ]\n}\n\n\
                pub fn migrations() -> Vec<Box<dyn elyra::db::RustMigration>> {\n    Vec::new()\n}\n\n\
                pub fn seeders() -> Vec<Box<dyn elyra::seeder::Seeder>> {\n    Vec::new()\n}\n\n\
                /// Its commands take no ability of their own: a reminder is its user's.\n\
                pub const ABILITIES: &[&str] = &[];\n";
    match backend {
        Some(path) => format!(
            "{head}use elyra::backend::Backend;\n\
             use elyra::db::reminders::Reminder;\n\
             use elyra::{{command, Ctx, Result}};\n\
             use serde_json::json;\n\n\
             /// The user's reminders, the open ones soonest first, the done ones too with\n\
             /// `done`: Laravel's `Route::elyraReminders()`.\n\
             #[command]\n\
             pub async fn reminders_index(ctx: Ctx, done: bool) -> Result<Vec<Reminder>> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .get(\"{path}\")\n        \
             .query(&json!({{ \"done\": if done {{ \"1\" }} else {{ \"0\" }} }}))\n        .json()\n        .await?)\n}}\n\n\
             /// Mark one done.\n\
             #[command]\n\
             pub async fn reminders_done(ctx: Ctx, id: i64) -> Result<Reminder> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .patch(format!(\"{path}/{{id}}\"))\n        \
             .body(&json!({{ \"done\": true }}))\n        .json()\n        .await?)\n}}\n\n\
             /// Move one to `at` (unix seconds): told again then.\n\
             #[command]\n\
             pub async fn reminders_snooze(ctx: Ctx, id: i64, at: i64) -> Result<Reminder> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .patch(format!(\"{path}/{{id}}\"))\n        \
             .body(&json!({{ \"at\": at }}))\n        .json()\n        .await?)\n}}\n\n\
             /// Delete one.\n\
             #[command]\n\
             pub async fn reminders_delete(ctx: Ctx, id: i64) -> Result<()> {{\n    \
             ctx.get::<Backend>()\n        .delete(format!(\"{path}/{{id}}\"))\n        .send()\n        .await?;\n    \
             Ok(())\n}}\n\n\
             {tail}"
        ),
        None => format!(
            "{head}use elyra::db::reminders::{{self, Reminder}};\n\
             use elyra::{{command, Ctx, Database, Result}};\n\n\
             /// The user's reminders, the open ones soonest first, the done ones too with\n\
             /// `done`. Live: one set in another window shows at once.\n\
             #[command(live)]\n\
             pub async fn reminders_index(ctx: Ctx, done: bool) -> Result<Vec<Reminder>> {{\n    \
             let db = ctx.get::<Database>();\n    \
             Ok(reminders::mine(&db, done, 200).await?)\n}}\n\n\
             /// Mark one done.\n\
             #[command]\n\
             pub async fn reminders_done(ctx: Ctx, id: i64) -> Result<Reminder> {{\n    \
             let db = ctx.get::<Database>();\n    \
             Ok(reminders::done(&db, id).await?)\n}}\n\n\
             /// Move one to `at` (unix seconds): told again then.\n\
             #[command]\n\
             pub async fn reminders_snooze(ctx: Ctx, id: i64, at: i64) -> Result<Reminder> {{\n    \
             let db = ctx.get::<Database>();\n    \
             Ok(reminders::snooze(&db, id, at).await?)\n}}\n\n\
             /// Delete one.\n\
             #[command]\n\
             pub async fn reminders_delete(ctx: Ctx, id: i64) -> Result<()> {{\n    \
             let db = ctx.get::<Database>();\n    \
             Ok(reminders::delete(&db, id).await?)\n}}\n\n\
             {tail}"
        ),
    }
}

const INDEX_JS: &str = r#"// The user's reminders (RFC 0095) — generated by `rata make:reminders`, and
// yours to change. rata lists this folder in ../index.js.

export const routes = {
  "/reminders": () => import("./Index.svelte"),
};

export const nav = [{ label: "Reminders", path: "/reminders" }];
"#;

/// `Index.svelte`: `<Reminders>` over the commands, each linked to its record.
pub(crate) fn page(models: &[Kept], live: bool) -> String {
    let entries: Vec<String> = models
        .iter()
        .map(|m| format!("    {}: {{ one: {} }},\n", m.plural, js_string(&m.one)))
        .collect();
    let paths: Vec<String> = models
        .iter()
        .filter(|m| m.page)
        .map(|m| format!("{0}: \"/{0}\"", m.plural))
        .collect();
    let (live_import, live_store, watch) = if live {
        (
            ", live",
            "\n  // Live: a reminder set, done or snoozed in another window shows here.\n  \
             const open = $derived(live.reminders_index(false));\n",
            "\n    watch={$open.value}",
        )
    } else {
        ("", "", "")
    };
    format!(
        r#"<!--
  The user's reminders — generated by `rata make:reminders`, and yours to
  change (RFC 0095).
-->
<script>
  import {{ Reminders }} from "@elyra/ui";
  import {{ api{live_import} }} from "../../bindings";

  /** What each model calls a record, by its name. */
  const models = {{
{entries}  }};
  /** Each model's pages, for a reminder's link. */
  const paths = {{ {paths} }};
  const href = (model, id) => (paths[model] ? `#${{paths[model]}}/${{id}}` : undefined);
{live_store}</script>

<section class="reminders">
  <h2>Reminders</h2>
  <Reminders
    of={{(done) => api.reminders_index(done)}}
    ondone={{(r) => api.reminders_done(r.id)}}
    onsnooze={{(r, at) => api.reminders_snooze(r.id, at)}}
    ondelete={{(r) => api.reminders_delete(r.id)}}
    {{models}}
    {{href}}{watch}
  />
</section>

<style>
  .reminders {{ max-width: 720px; }}
  .reminders h2 {{ margin: 0 0 12px; font-size: 18px; font-weight: 600; }}
</style>
"#,
        entries = entries.concat(),
        paths = paths.join(", "),
    )
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invoices() -> Kept {
        Kept {
            plural: "invoices".into(),
            one: "invoice".into(),
            page: true,
        }
    }

    #[test]
    fn locally_the_users_own() {
        let src = rust(None);
        assert!(src.contains("#[command(live)]\npub async fn reminders_index(ctx: Ctx, done: bool) -> Result<Vec<Reminder>> {"), "{src}");
        assert!(src.contains("reminders::mine(&db, done, 200)"));
        assert!(src.contains("reminders::snooze(&db, id, at)"));
        assert!(src.contains("        reminders_delete\n    ]"), "{src}");
        assert!(src.contains("pub const ABILITIES: &[&str] = &[];"));
    }

    #[test]
    fn over_laravel_the_routes() {
        let src = rust(Some("/api/elyra/reminders"));
        assert!(src.contains(".get(\"/api/elyra/reminders\")"), "{src}");
        assert!(src.contains(".patch(format!(\"/api/elyra/reminders/{id}\"))"));
        assert!(src.contains(".body(&json!({ \"at\": at }))"));
        assert!(src.contains(".delete(format!(\"/api/elyra/reminders/{id}\"))"));
    }

    #[test]
    fn the_page_names_the_models_and_links_the_ones_with_pages() {
        let notes = Kept {
            plural: "notes".into(),
            one: "note".into(),
            page: false,
        };
        let page = page(&[invoices(), notes], true);
        assert!(page.contains("invoices: { one: \"invoice\" },"), "{page}");
        assert!(
            page.contains("const paths = { invoices: \"/invoices\" };"),
            "{page}"
        );
        assert!(page.contains("const open = $derived(live.reminders_index(false));"));
        assert!(page.contains("watch={$open.value}"));
        assert!(page.contains("onsnooze={(r, at) => api.reminders_snooze(r.id, at)}"));
        let remote = super::page(&[invoices()], false);
        assert!(!remote.contains("live"), "{remote}");
    }

    #[test]
    fn arguments() {
        let opts = parse_args(&["--backend".into(), "/api/elyra/reminders/".into()]).unwrap();
        assert_eq!(opts.backend.as_deref(), Some("/api/elyra/reminders"));
        assert!(parse_args(&["--backend".into()]).is_err());
        assert!(parse_args(&["--view".into()]).is_err());
    }
}
