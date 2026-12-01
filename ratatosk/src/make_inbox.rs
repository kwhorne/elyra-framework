//! `rata make:inbox --backend /api/elyra/inbox` (RFC 0099): the user's open
//! work across the app in one place. It writes the commands that read it
//! (`inbox_index`, `inbox_counts`) and act on a reminder in it
//! (`inbox_done`, `inbox_snooze`), and an `#/inbox` page with `<Inbox>`,
//! its navigation item counted by `inboxCount`. Over Laravel only: it asks
//! `Route::elyraInbox()`, which rata prints with the backend resources that
//! have approvals, a person field or reminders. The files are the app's to
//! change; rata lists the folders in the registries.

use std::path::Path;

use crate::config::Config;
use crate::make_resource::names;
use crate::resource::{self, Layout};

pub fn make_inbox(cfg: &Config) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    run(cfg, &args)
}

#[derive(Debug)]
struct Options {
    force: bool,
    dry_run: bool,
    /// `--backend /api/elyra/inbox`: Laravel's `Route::elyraInbox()`.
    backend: String,
}

const USAGE: &str = "usage: rata make:inbox --backend /api/elyra/inbox [--dry-run] [--force]";

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut force = false;
    let mut dry_run = false;
    let mut backend = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--force" => force = true,
            "--dry-run" => dry_run = true,
            "--backend" => {
                let path = args
                    .next()
                    .filter(|p| p.starts_with('/'))
                    .ok_or("--backend takes the inbox's path, e.g. `--backend /api/elyra/inbox`")?;
                backend = Some(path.trim_end_matches('/').to_string());
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    let backend = backend.ok_or(format!(
        "the inbox is over Laravel: approvals and person fields are (RFC 0099)\n{USAGE}"
    ))?;
    Ok(Options {
        force,
        dry_run,
        backend,
    })
}

/// A backend resource with work in the inbox.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    /// `Invoice`: the Laravel model.
    pub(crate) ty: String,
    /// `invoices`: the inbox's `model`, and the pages' path.
    pub(crate) plural: String,
    /// `invoice`, for "Invoice 2041".
    pub(crate) one: String,
    /// Whether it has approvals (`--approval`): approved and declined from
    /// the inbox (RFC 0100).
    pub(crate) approval: bool,
    /// Whether it's taken from a team (a `team` and a `user` field): taken
    /// from the inbox's *For my teams* (RFC 0102).
    pub(crate) take: bool,
}

/// The backend resources under `layout` with approvals (`--approval`), a
/// person field or reminders (`--remind`).
fn kept(layout: &Layout) -> Vec<Kept> {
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
        if !commands.contains("get::<Backend>()") {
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
        let p = &n.plural;
        let works = [
            format!("pub async fn {p}_ask_approval("),
            format!("pub async fn {p}_person("),
            format!("pub async fn {p}_remind("),
            format!("pub async fn {p}_take("),
        ];
        if !works.iter().any(|w| commands.contains(w.as_str())) {
            continue;
        }
        out.push(Kept {
            approval: commands.contains(works[0].as_str()),
            take: commands.contains(works[3].as_str()),
            ty,
            one: n.human.clone(),
            plural: n.plural,
        });
    }
    out
}

fn run(cfg: &Config, args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let layout = Layout::new(&cfg.root, Path::new(&cfg.frontend_dir));
    let models = kept(&layout);
    if models.is_empty() {
        return Err(
            "no backend resource has work for an inbox: `rata make:resource <Model> --backend \
             /api/<plural> --approval` (or a person field, or `--remind`) first (RFC 0099)"
                .to_string(),
        );
    }
    let rust_dir = layout.rust.join("inbox");
    let js_dir = layout.js.join("inbox");
    for dir in [&rust_dir, &js_dir] {
        if dir.exists() && !opts.force {
            return Err(format!(
                "{} already exists — pass --force to regenerate it",
                dir.display()
            ));
        }
    }
    let files = [
        (rust_dir.join("mod.rs"), rust(&opts.backend)),
        (js_dir.join("index.js"), INDEX_JS.to_string()),
        (js_dir.join("Index.svelte"), page(&models)),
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
        "\nCommands: inbox_index, inbox_counts, inbox_done, inbox_snooze — over {}",
        plurals.join(", ")
    );
    println!("Page: #/inbox, in the navigation with its count.");
    println!("{}", laravel_hint(&opts.backend, &models));
    Ok(())
}

/// What the Laravel side needs, answering `path`.
pub(crate) fn laravel_hint(path: &str, models: &[Kept]) -> String {
    let list = models
        .iter()
        .map(|m| format!("'{}' => \\App\\Models\\{}::class", m.plural, m.ty))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\nOn the Laravel side (RFC 0099), inside `auth:sanctum`, answering `{path}`:\n\n  \
         Route::elyraInbox([{list}]);\n\n\
         A model's `scopeInbox($query)` narrows what's assigned (an app's \"not closed\");\n\
         each record is listed only for a user its `view` policy lets see it."
    )
}

/// Where the package's reminders are, beside the inbox: `/api/elyra/reminders`.
fn reminders_path(inbox: &str) -> String {
    match inbox.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/reminders"),
        None => "/reminders".to_string(),
    }
}

/// `src/resources/inbox/mod.rs`: the commands, over Laravel.
pub(crate) fn rust(path: &str) -> String {
    let reminders = reminders_path(path);
    format!(
        "//! The user's inbox (RFC 0099) — generated by `rata make:inbox`, and yours\n\
         //! to change. rata lists it in `../mod.rs`.\n\n\
         use std::collections::BTreeMap;\n\n\
         use elyra::backend::Backend;\n\
         use elyra::{{command, Ctx, Result}};\n\
         use serde_json::json;\n\n\
         /// The user's open work: `{{ waiting, assigned, reminders, counts }}`, each\n\
         /// section its first 50, newest first: Laravel's `Route::elyraInbox()`.\n\
         #[command]\n\
         pub async fn inbox_index(ctx: Ctx) -> Result<serde_json::Value> {{\n    \
         Ok(ctx.get::<Backend>().get(\"{path}\").json().await?)\n}}\n\n\
         /// How many of each: `{{ waiting, assigned, reminders }}`, for the navigation.\n\
         #[command]\n\
         pub async fn inbox_counts(ctx: Ctx) -> Result<BTreeMap<String, i64>> {{\n    \
         Ok(ctx\n        .get::<Backend>()\n        .get(\"{path}/counts\")\n        .json()\n        .await?)\n}}\n\n\
         /// A reminder in it done: the package's reminders (RFC 0095).\n\
         #[command]\n\
         pub async fn inbox_done(ctx: Ctx, id: i64) -> Result<serde_json::Value> {{\n    \
         Ok(ctx\n        .get::<Backend>()\n        .patch(format!(\"{reminders}/{{id}}\"))\n        \
         .body(&json!({{ \"done\": true }}))\n        .json()\n        .await?)\n}}\n\n\
         /// A reminder in it moved to `at` (unix seconds): told again then.\n\
         #[command]\n\
         pub async fn inbox_snooze(ctx: Ctx, id: i64, at: i64) -> Result<serde_json::Value> {{\n    \
         Ok(ctx\n        .get::<Backend>()\n        .patch(format!(\"{reminders}/{{id}}\"))\n        \
         .body(&json!({{ \"at\": at }}))\n        .json()\n        .await?)\n}}\n\n\
         pub fn commands() -> Vec<Box<dyn elyra::Command>> {{\n    \
         elyra::commands![inbox_index, inbox_counts, inbox_done, inbox_snooze]\n}}\n\n\
         pub fn migrations() -> Vec<Box<dyn elyra::db::RustMigration>> {{\n    Vec::new()\n}}\n\n\
         pub fn seeders() -> Vec<Box<dyn elyra::seeder::Seeder>> {{\n    Vec::new()\n}}\n\n\
         /// Its commands take no ability of their own: the server lists only what\n\
         /// the user may see.\n\
         pub const ABILITIES: &[&str] = &[];\n"
    )
}

const INDEX_JS: &str = r#"// The user's inbox (RFC 0099) — generated by `rata make:inbox`, and yours
// to change. rata lists this folder in ../index.js.
import { inboxCount } from "@elyra/runtime";
import { api } from "../../bindings";

/** How much waits for the user, for the navigation: read again on the notices that change it. */
export const count = inboxCount(() => api.inbox_counts());

export const routes = {
  "/inbox": () => import("./Index.svelte"),
};

export const nav = [{ label: "For me", path: "/inbox", count }];
"#;

/// `Index.svelte`: `<Inbox>` over the commands, read again with the count.
pub(crate) fn page(models: &[Kept]) -> String {
    let entries: String = models
        .iter()
        .map(|m| format!("    {}: {{ one: {} }},\n", m.plural, js_string(&m.one)))
        .collect();
    // Approved and declined where it waits (RFC 0100), through each model's
    // own commands; the item's record is its key as text.
    let approved: Vec<&Kept> = models.iter().filter(|m| m.approval).collect();
    // Taken from a team where it waits (RFC 0102).
    let taken: Vec<&Kept> = models.iter().filter(|m| m.take).collect();
    let (take_script, take_props) = if taken.is_empty() {
        (String::new(), String::new())
    } else {
        let take: String = taken
            .iter()
            .map(|m| format!("    {0}: (id) => api.{0}_take(id),\n", m.plural))
            .collect();
        (
            format!("\n  /** Each model's *Take it*, for an item given to a team of the user's (RFC 0102). */\n  const take = {{\n{take}  }};\n"),
            "    ontake={(item) => take[item.model](Number(item.record))}\n".to_string(),
        )
    };
    let (approval_script, approval_props) = if approved.is_empty() {
        (String::new(), String::new())
    } else {
        let approve: String = approved
            .iter()
            .map(|m| format!("    {0}: (id) => api.{0}_approve(id),\n", m.plural))
            .collect();
        let decline: String = approved
            .iter()
            .map(|m| {
                format!(
                    "    {0}: (id, reason) => api.{0}_decline(id, reason),\n",
                    m.plural
                )
            })
            .collect();
        (
            format!(
                "\n  /** Each model's approve and decline, for an item waiting for the user (RFC 0100). */\n  \
                 const approve = {{\n{approve}  }};\n  const decline = {{\n{decline}  }};\n"
            ),
            "    onapprove={(item) => approve[item.model](Number(item.record))}\n    \
             ondecline={(item, reason) => decline[item.model](Number(item.record), reason)}\n"
                .to_string(),
        )
    };
    format!(
        r#"<!--
  The user's inbox — generated by `rata make:inbox`, and yours to change
  (RFC 0099).
-->
<script>
  import {{ Inbox }} from "@elyra/ui";
  import {{ api }} from "../../bindings";
  import {{ count }} from "./index.js";

  /** What each model calls a record, by its name. */
  const models = {{
{entries}  }};
{approval_script}{take_script}</script>

<section class="inbox">
  <h2>For me</h2>
  <!-- Read again when the count changes: a notice of new work arrived. -->
  <Inbox
    of={{() => api.inbox_index()}}
    ondone={{(item) => api.inbox_done(item.reminder.id)}}
    onsnooze={{(item, at) => api.inbox_snooze(item.reminder.id, at)}}
{approval_props}{take_props}    onchange={{() => count.refresh()}}
    {{models}}
    watch={{$count}}
  />
</section>

<style>
  .inbox {{ max-width: 720px; }}
  .inbox h2 {{ margin: 0 0 12px; font-size: 18px; font-weight: 600; }}
</style>
"#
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
            ty: "Invoice".into(),
            plural: "invoices".into(),
            one: "invoice".into(),
            approval: true,
            take: false,
        }
    }

    #[test]
    fn the_commands_over_laravel() {
        let src = rust("/api/elyra/inbox");
        assert!(
            src.contains("pub async fn inbox_index(ctx: Ctx) -> Result<serde_json::Value> {\n    Ok(ctx.get::<Backend>().get(\"/api/elyra/inbox\").json().await?)"),
            "{src}"
        );
        assert!(src.contains(".get(\"/api/elyra/inbox/counts\")"), "{src}");
        assert!(
            src.contains("pub async fn inbox_counts(ctx: Ctx) -> Result<BTreeMap<String, i64>>")
        );
        // A reminder's done and snooze are the package's reminders.
        assert!(
            src.contains(".patch(format!(\"/api/elyra/reminders/{id}\"))"),
            "{src}"
        );
        assert!(src.contains(".body(&json!({ \"done\": true }))"));
        assert!(src.contains(".body(&json!({ \"at\": at }))"));
        assert!(
            src.contains("elyra::commands![inbox_index, inbox_counts, inbox_done, inbox_snooze]")
        );
        assert!(src.contains("pub const ABILITIES: &[&str] = &[];"));
    }

    #[test]
    fn the_page_and_its_count() {
        let page = page(&[invoices()]);
        assert!(page.contains("invoices: { one: \"invoice\" },"), "{page}");
        assert!(page.contains("ondone={(item) => api.inbox_done(item.reminder.id)}"));
        assert!(page.contains("onchange={() => count.refresh()}"));
        assert!(page.contains("watch={$count}"));
        assert!(INDEX_JS.contains("export const count = inboxCount(() => api.inbox_counts());"));
        assert!(INDEX_JS.contains("nav = [{ label: \"For me\", path: \"/inbox\", count }]"));
        // Approved and declined from it, by each model's commands (RFC 0100).
        assert!(
            page.contains("invoices: (id) => api.invoices_approve(id),"),
            "{page}"
        );
        assert!(page.contains("invoices: (id, reason) => api.invoices_decline(id, reason),"));
        assert!(page.contains("onapprove={(item) => approve[item.model](Number(item.record))}"));
        // A model without approvals: none.
        let cases = Kept {
            ty: "CaseFile".into(),
            plural: "case_files".into(),
            one: "case file".into(),
            approval: false,
            take: true,
        };
        let page = super::page(&[cases]);
        assert!(!page.contains("onapprove"), "{page}");
        // Taken from a team in the inbox (RFC 0102).
        assert!(
            page.contains("case_files: (id) => api.case_files_take(id),"),
            "{page}"
        );
        assert!(
            page.contains("ontake={(item) => take[item.model](Number(item.record))}"),
            "{page}"
        );
    }

    #[test]
    fn the_laravel_side() {
        let hint = laravel_hint("/api/elyra/inbox", &[invoices()]);
        assert!(
            hint.contains("Route::elyraInbox(['invoices' => \\App\\Models\\Invoice::class]);"),
            "{hint}"
        );
        assert!(hint.contains("scopeInbox"));
    }

    #[test]
    fn arguments() {
        let opts = parse_args(&["--backend".into(), "/api/elyra/inbox/".into()]).unwrap();
        assert_eq!(opts.backend, "/api/elyra/inbox");
        assert_eq!(reminders_path(&opts.backend), "/api/elyra/reminders");
        let err = parse_args(&[]).unwrap_err();
        assert!(err.contains("over Laravel"), "{err}");
        assert!(parse_args(&["--backend".into()]).is_err());
        assert!(parse_args(&["--view".into()]).is_err());
    }
}
