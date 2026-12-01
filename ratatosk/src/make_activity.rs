//! `rata make:activity` (RFC 0090): the app's activity, every record's
//! history in one place. It finds the resources whose model keeps its
//! history (`#[model(history)]`, `make:resource --history`) and writes the
//! commands that read their lines (`activity_index`, `activity_batch`,
//! `activity_users`) and an `#/activity` page with `<Activity>`. Locally the
//! commands read `_elyra_history`, each model only for a user who may view
//! it; with `--backend` they ask Laravel's `Route::elyraActivity()`. The
//! files are the app's to change; rata lists the folders in the registries.

use std::path::Path;

use crate::config::Config;
use crate::make_resource::{derives, model_info, module_path, names};
use crate::resource::{self, Layout};
use crate::resource_views::humanize;

pub fn make_activity(cfg: &Config) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    run(cfg, &args)
}

#[derive(Debug)]
struct Options {
    force: bool,
    dry_run: bool,
    /// `--backend /api/elyra/activity`: Laravel's `Route::elyraActivity()`.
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
                    "--backend takes the activity's path, e.g. `--backend /api/elyra/activity`",
                )?;
                opts.backend = Some(path.trim_end_matches('/').to_string());
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(opts)
}

/// A resource whose lines the activity shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    /// The model's table: what a line's `model` is.
    pub(crate) table: String,
    /// `invoices`: the pages' path and the commands' prefix.
    pub(crate) plural: String,
    /// `invoice`, for "Ada changed invoice 2041".
    pub(crate) one: String,
    /// `Invoices`, for the filter.
    pub(crate) label: String,
    /// The ability that lets a user view it, when its commands take one.
    pub(crate) ability: Option<String>,
    /// Whether it has a detail page to link a line to.
    pub(crate) page: bool,
    /// Its fields' labels, by key.
    pub(crate) fields: Vec<(String, String)>,
    /// Whether its records have comments (RFC 0093).
    pub(crate) comments: bool,
}

/// The resources under `layout` whose model keeps its history: the local
/// ones, or with `backend` the ones over Laravel.
fn kept(layout: &Layout, backend: bool) -> Result<Vec<Kept>, String> {
    let Ok(read) = std::fs::read_dir(&layout.rust) else {
        return Ok(Vec::new());
    };
    let src = layout.rust.parent().unwrap_or(&layout.rust).to_path_buf();
    let mut dirs: Vec<_> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let file = dir.join("model.rs");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let commands = std::fs::read_to_string(dir.join("commands.rs")).unwrap_or_default();
        if commands.contains("get::<Backend>()") != backend {
            continue;
        }
        let Ok(parsed) = syn::parse_file(&text) else {
            continue;
        };
        for item in parsed.items {
            let syn::Item::Struct(item) = item else {
                continue;
            };
            if !derives(&item.attrs).iter().any(|d| d == "Model") {
                continue;
            }
            let info = model_info(&item, module_path(&src, &file))?;
            if !info.history && !info.comments {
                continue;
            }
            let n = names(&info.name);
            let view = format!("can = \"{}.view\"", n.plural);
            out.push(Kept {
                table: info.table.clone(),
                ability: commands
                    .contains(&view)
                    .then(|| format!("{}.view", n.plural)),
                page: layout.js.join(&n.plural).join("Show.svelte").is_file(),
                label: humanize(&n.plural),
                one: n.human.clone(),
                fields: info
                    .editable
                    .iter()
                    .map(|f| (f.name.clone(), humanize(&f.name)))
                    .collect(),
                comments: info.comments,
                plural: n.plural,
            });
        }
    }
    Ok(out)
}

fn run(cfg: &Config, args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let layout = Layout::new(&cfg.root, Path::new(&cfg.frontend_dir));
    let models = kept(&layout, opts.backend.is_some())?;
    if models.is_empty() {
        return Err(format!(
            "no {}resource keeps its history: `rata make:resource <Model> --history{}` first (RFC 0089)",
            if opts.backend.is_some() { "--backend " } else { "" },
            if opts.backend.is_some() {
                " --backend /api/<plural>"
            } else {
                ""
            },
        ));
    }
    let rust_dir = layout.rust.join("activity");
    let js_dir = layout.js.join("activity");
    for dir in [&rust_dir, &js_dir] {
        if dir.exists() && !opts.force {
            return Err(format!(
                "{} already exists — pass --force to regenerate it",
                dir.display()
            ));
        }
    }
    let files = [
        (
            rust_dir.join("mod.rs"),
            rust(&models, opts.backend.as_deref()),
        ),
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

    let tables: Vec<&str> = models.iter().map(|m| m.table.as_str()).collect();
    println!(
        "\nCommands: activity_index, activity_batch, activity_users — over {}",
        tables.join(", ")
    );
    println!("Page: #/activity, in the navigation.");
    if let Some(path) = &opts.backend {
        let entries: Vec<String> = models
            .iter()
            .map(|m| {
                let ty = names_of(&m.one);
                format!("'{}' => {ty}::class", m.table)
            })
            .collect();
        println!(
            "\nOn the Laravel side (RFC 0090), inside `auth:sanctum`, answering `{path}`:\n\n  \
             Route::elyraActivity([{}]);\n\n\
             Each model only for a user its policy's `viewAny` lets list them.",
            entries.join(", ")
        );
    }
    Ok(())
}

/// `Invoice` from `invoice`, `LineItem` from `line item`.
fn names_of(human: &str) -> String {
    human
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// `src/resources/activity/mod.rs`: the commands, local or over Laravel.
pub(crate) fn rust(models: &[Kept], backend: Option<&str>) -> String {
    // The comments beside the lines (RFC 0093), when a model has them.
    let commented = models.iter().any(|m| m.comments);
    let head = "//! The app's activity (RFC 0090) — generated by `rata make:activity`, and\n\
                //! yours to change. rata lists it in `../mod.rs`.\n\n";
    let common = "/// What the page asks for: the models, who, what and when, and `before` a\n\
                  /// line's id for the next page.\n\
                  #[derive(Debug, Default, Serialize, Deserialize, specta::Type)]\n\
                  pub struct ActivityQuery {\n    \
                  #[serde(default)]\n    pub models: Vec<String>,\n    \
                  #[serde(default)]\n    pub user: Option<String>,\n    \
                  #[serde(default)]\n    pub actions: Vec<String>,\n    \
                  #[serde(default)]\n    pub since: Option<i64>,\n    \
                  #[serde(default)]\n    pub until: Option<i64>,\n    \
                  #[serde(default)]\n    pub before: Option<i64>,\n}\n\n";
    let registered = if commented {
        "elyra::commands![\n        activity_index,\n        activity_comments,\n        activity_batch,\n        activity_users\n    ]"
    } else {
        "elyra::commands![activity_index, activity_batch, activity_users]"
    };
    let tail =
        "pub fn migrations() -> Vec<Box<dyn elyra::db::RustMigration>> {\n    Vec::new()\n}\n\n\
                pub fn seeders() -> Vec<Box<dyn elyra::seeder::Seeder>> {\n    Vec::new()\n}\n\n\
                /// Its commands take no ability of their own: each model's lines are\n\
                /// read only for a user who may view it.\n\
                pub const ABILITIES: &[&str] = &[];\n";
    let tail = format!(
        "pub fn commands() -> Vec<Box<dyn elyra::Command>> {{\n    {registered}\n}}\n\n{tail}"
    );
    match backend {
        Some(path) => format!(
            "{head}use elyra::backend::Backend;\n\
             {comment_import}\
             use elyra::db::history::{{Actor, Line}};\n\
             use elyra::{{command, Ctx, Result}};\n\
             use serde::{{Deserialize, Serialize}};\n\n\
             {common}\
             /// The lines, newest first, 25 a page, a batch as one: Laravel's\n\
             /// `Route::elyraActivity()`, each model only for a user its `viewAny` lets\n\
             /// list them.\n\
             #[command]\n\
             pub async fn activity_index(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Line>> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .get(\"{path}\")\n        .query(&query)\n        .json()\n        .await?)\n}}\n\n\
             {remote_comments}\
             /// A batch's lines, in the order written.\n\
             #[command]\n\
             pub async fn activity_batch(ctx: Ctx, batch: String) -> Result<Vec<Line>> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .get(format!(\"{path}/batches/{{batch}}\"))\n        .json()\n        .await?)\n}}\n\n\
             /// Who wrote the lines the user may see.\n\
             #[command]\n\
             pub async fn activity_users(ctx: Ctx) -> Result<Vec<Actor>> {{\n    \
             Ok(ctx\n        .get::<Backend>()\n        .get(\"{path}/users\")\n        .json()\n        .await?)\n}}\n\n\
             {tail}",
            remote_comments = if commented {
                format!(
                    "/// The comments on the models with them (RFC 0093), newest first, 25 a\n\
                     /// page, filtered as the lines are.\n\
                     #[command]\n\
                     pub async fn activity_comments(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Comment>> {{\n    \
                     Ok(ctx\n        .get::<Backend>()\n        .get(\"{path}/comments\")\n        .query(&query)\n        .json()\n        .await?)\n}}\n\n"
                )
            } else {
                String::new()
            },
            comment_import = if commented {
                "use elyra::db::comments::Comment;\n"
            } else {
                ""
            },
        ),
        None => {
            let items: Vec<String> = models
                .iter()
                .map(|m| match &m.ability {
                    Some(a) => format!("(\"{}\", Some(\"{a}\"))", m.table),
                    None => format!("(\"{}\", None)", m.table),
                })
                .collect();
            // As rustfmt has it: on one line while the array is short.
            let one_line = format!("[{}]", items.join(", "));
            let list = if one_line.len() <= 60 {
                one_line
            } else {
                format!(
                    "[\n{}]",
                    items.iter().map(|i| format!("    {i},\n")).collect::<String>()
                )
            };
            format!(
                "{head}{comment_import}\
                 use elyra::db::history::{{self, ActivityFilter, Actor, Line}};\n\
                 use elyra::{{command, Ctx, Database, Result}};\n\
                 use serde::{{Deserialize, Serialize}};\n\n\
                 /// The models whose lines the activity reads, by table, with the ability\n\
                 /// that lets a user view each.\n\
                 const MODELS: &[(&str, Option<&str>)] = &{};\n\n\
                 /// The tables of the models the user may view; only those asked for, when any.\n\
                 fn visible(ctx: &Ctx, asked: &[String]) -> Vec<String> {{\n    \
                 MODELS\n        .iter()\n        \
                 .filter(|(table, _)| asked.is_empty() || asked.iter().any(|a| a == table))\n        \
                 .filter(|(_, ability)| ability.is_none_or(|a| elyra::security::may(ctx, a)))\n        \
                 .map(|(table, _)| table.to_string())\n        .collect()\n}}\n\n\
                 {common}\
                 /// The lines, newest first, 25 a page, a batch as one. Live: a write to any\n\
                 /// of them shows at once.\n\
                 #[command(live)]\n\
                 pub async fn activity_index(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Line>> {{\n    \
                 let db = ctx.get::<Database>();\n    \
                 let filter = ActivityFilter {{\n        \
                 models: visible(&ctx, &query.models),\n        \
                 user: query.user,\n        \
                 actions: query.actions,\n        \
                 since: query.since,\n        \
                 until: query.until,\n    }};\n    \
                 Ok(history::activity(&db, &filter, query.before, 25).await?)\n}}\n\n\
                 {local_comments}\
                 /// A batch's lines, in the order written, of the models the user may view.\n\
                 #[command]\n\
                 pub async fn activity_batch(ctx: Ctx, batch: String) -> Result<Vec<Line>> {{\n    \
                 let db = ctx.get::<Database>();\n    \
                 let models = visible(&ctx, &[]);\n    \
                 Ok(history::batch(&db, &batch, None, 1000)\n        .await?\n        .into_iter()\n        \
                 .filter(|line| models.contains(&line.model))\n        .collect())\n}}\n\n\
                 {users}\
                 {tail}",
                list,
                comment_import = if commented {
                    "use elyra::db::comments::{self, Comment};\n"
                } else {
                    ""
                },
                local_comments = if commented {
                    "/// The comments on the models the user may view (RFC 0093), newest first,\n\
                     /// 25 a page, filtered as the lines are. Live: a comment shows at once.\n\
                     #[command(live)]\n\
                     pub async fn activity_comments(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Comment>> {\n    \
                     let db = ctx.get::<Database>();\n    \
                     let filter = ActivityFilter {\n        \
                     models: visible(&ctx, &query.models),\n        \
                     user: query.user,\n        \
                     actions: query.actions,\n        \
                     since: query.since,\n        \
                     until: query.until,\n    };\n    \
                     Ok(comments::activity(&db, &filter, query.before, 25).await?)\n}\n\n"
                } else {
                    ""
                },
                users = if commented {
                    "/// Who wrote the lines, or the comments, the user may see. Live, so the\n\
                     /// page hears a new one.\n\
                     #[command(live)]\n\
                     pub async fn activity_users(ctx: Ctx) -> Result<Vec<Actor>> {\n    \
                     let db = ctx.get::<Database>();\n    \
                     let models = visible(&ctx, &[]);\n    \
                     let mut people = history::users(&db, &models).await?;\n    \
                     for author in comments::authors(&db, &models).await? {\n        \
                     if !people.iter().any(|p| p.id == author.id) {\n            \
                     people.push(author);\n        }\n    }\n    \
                     people.sort_by(|a, b| a.name.cmp(&b.name));\n    \
                     Ok(people)\n}\n\n"
                } else {
                    "/// Who wrote the lines the user may see. Live, so the page hears a new line.\n\
                     #[command(live)]\n\
                     pub async fn activity_users(ctx: Ctx) -> Result<Vec<Actor>> {\n    \
                     let db = ctx.get::<Database>();\n    \
                     Ok(history::users(&db, &visible(&ctx, &[])).await?)\n}\n\n"
                },
            )
        }
    }
}

const INDEX_JS: &str = r#"// The app's activity (RFC 0090) — generated by `rata make:activity`, and
// yours to change. rata lists this folder in ../index.js.

export const routes = {
  "/activity": () => import("./Index.svelte"),
};

export const nav = [{ label: "Activity", path: "/activity" }];
"#;

/// `Index.svelte`: `<Activity>` over the commands, its filters in the URL.
pub(crate) fn page(models: &[Kept], live: bool) -> String {
    let comments = if models.iter().any(|m| m.comments) {
        "\n    comments={(query) => api.activity_comments(query)}"
    } else {
        ""
    };
    let entries: Vec<String> = models
        .iter()
        .map(|m| {
            let fields: Vec<String> = m
                .fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", js_string(v)))
                .collect();
            format!(
                "    {}: {{ label: {}, one: {}, fields: {{ {} }} }},\n",
                m.table,
                js_string(&m.label),
                js_string(&m.one),
                fields.join(", ")
            )
        })
        .collect();
    let paths: Vec<String> = models
        .iter()
        .filter(|m| m.page)
        .map(|m| format!("{}: \"/{}\"", m.table, m.plural))
        .collect();
    let (live_import, live_store, watch) = if live {
        (
            ", live",
            "\n  // Live: who wrote lines re-reads on every write, so the feed hears it.\n  \
             const people = $derived(live.activity_users());\n",
            " watch={$people.value}",
        )
    } else {
        ("", "", "")
    };
    format!(
        r#"<!--
  The app's activity — generated by `rata make:activity`, and yours to change.
  Every record's history in one place (RFC 0090); its filters are in the URL.
-->
<script>
  import {{ untrack }} from "svelte";
  import {{ navigate, route }} from "@elyra/runtime";
  import {{ Activity }} from "@elyra/ui";
  import {{ api{live_import} }} from "../../bindings";

  /** The models it shows, by table: their labels, and their fields'. */
  const models = {{
{entries}  }};
  /** Each model's pages, for a line's link. */
  const paths = {{ {paths} }};
  const href = (model, id) => (paths[model] ? `#${{paths[model]}}/${{id}}` : undefined);
{live_store}
  // The filters, from the URL and back to it.
  const KEYS = ["user", "model", "action", "when"];
  let filter = $state(Object.fromEntries(KEYS.map((k) => [k, $route.query?.[k] ?? undefined])));
  $effect(() => {{
    const query = Object.fromEntries(KEYS.filter((k) => filter[k]).map((k) => [k, filter[k]]));
    untrack(() => {{
      const now = $route.query ?? {{}};
      if (KEYS.some((k) => (now[k] ?? undefined) !== query[k])) navigate("/activity", {{ replace: true, query }});
    }});
  }});
</script>

<section class="activity">
  <h2>Activity</h2>
  <Activity
    of={{(query) => api.activity_index(query)}}{comments}
    batch={{(id) => api.activity_batch(id)}}
    users={{() => api.activity_users()}}
    {{models}}
    {{href}}
    bind:filter{watch}
  />
</section>

<style>
  .activity {{ max-width: 820px; }}
  .activity h2 {{ margin: 0 0 12px; font-size: 18px; font-weight: 600; }}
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
            table: "invoices".into(),
            plural: "invoices".into(),
            one: "invoice".into(),
            label: "Invoices".into(),
            ability: Some("invoices.view".into()),
            page: true,
            fields: vec![("status".into(), "Status".into())],
            comments: false,
        }
    }

    fn notes() -> Kept {
        Kept {
            table: "notes".into(),
            plural: "notes".into(),
            one: "note".into(),
            label: "Notes".into(),
            ability: None,
            page: false,
            fields: vec![],
            comments: false,
        }
    }

    #[test]
    fn locally_each_model_by_its_ability() {
        let src = rust(&[invoices(), notes()], None);
        // As rustfmt has it: one line while short, else one a line.
        assert!(
            src.contains("= &[(\"invoices\", Some(\"invoices.view\")), (\"notes\", None)];"),
            "{src}"
        );
        let many: Vec<Kept> = ["invoices", "customers", "payments"]
            .iter()
            .map(|t| Kept {
                table: t.to_string(),
                ability: Some(format!("{t}.view")),
                ..invoices()
            })
            .collect();
        let long = rust(&many, None);
        assert!(
            long.contains("= &[\n    (\"invoices\", Some(\"invoices.view\")),\n    (\"customers\", Some(\"customers.view\")),\n"),
            "{long}"
        );
        assert!(src.contains("elyra::security::may(ctx, a)"));
        assert!(src.contains("#[command(live)]\npub async fn activity_index(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Line>> {"));
        assert!(src.contains("history::activity(&db, &filter, query.before, 25)"));
        assert!(src.contains(".filter(|line| models.contains(&line.model))"));
        assert!(src.contains("elyra::commands![activity_index, activity_batch, activity_users]"));
        assert!(src.contains("pub const ABILITIES: &[&str] = &[];"));
    }

    #[test]
    fn over_laravel_the_routes() {
        let src = rust(&[invoices()], Some("/api/elyra/activity"));
        assert!(
            src.contains(".get(\"/api/elyra/activity\")\n        .query(&query)"),
            "{src}"
        );
        assert!(src.contains(".get(format!(\"/api/elyra/activity/batches/{batch}\"))"));
        assert!(src.contains(".get(\"/api/elyra/activity/users\")"));
        assert!(!src.contains("MODELS"));
    }

    #[test]
    fn the_page_names_the_models_and_links_the_ones_with_pages() {
        let page = page(&[invoices(), notes()], true);
        assert!(page.contains("invoices: { label: \"Invoices\", one: \"invoice\", fields: { status: \"Status\" } },"), "{page}");
        assert!(
            page.contains("const paths = { invoices: \"/invoices\" };"),
            "{page}"
        );
        assert!(page.contains("const people = $derived(live.activity_users());"));
        assert!(page.contains("bind:filter watch={$people.value}"));
        assert!(page.contains("navigate(\"/activity\", { replace: true, query })"));
        let remote = super::page(&[invoices()], false);
        assert!(!remote.contains("live"), "{remote}");
    }

    #[test]
    fn with_comments_the_comments_too() {
        // RFC 0093: a model with comments adds their command, the authors
        // among the people, and the page's `comments`.
        let talked = Kept {
            comments: true,
            ..invoices()
        };
        let src = rust(&[talked.clone(), notes()], None);
        assert!(
            src.contains("use elyra::db::comments::{self, Comment};"),
            "{src}"
        );
        assert!(
            src.contains("#[command(live)]\npub async fn activity_comments(ctx: Ctx, query: ActivityQuery) -> Result<Vec<Comment>> {"),
            "{src}"
        );
        assert!(src.contains("comments::activity(&db, &filter, query.before, 25)"));
        assert!(src.contains("for author in comments::authors(&db, &models).await? {"));
        assert!(src.contains("        activity_comments,\n"), "{src}");
        let remote = rust(std::slice::from_ref(&talked), Some("/api/elyra/activity"));
        assert!(
            remote.contains(".get(\"/api/elyra/activity/comments\")"),
            "{remote}"
        );
        assert!(
            remote.contains("use elyra::db::comments::Comment;"),
            "{remote}"
        );
        assert!(
            page(&[talked], true).contains("comments={(query) => api.activity_comments(query)}")
        );
        // Without: as before.
        assert!(!rust(&[invoices()], None).contains("comments"));
        assert!(!page(&[invoices()], true).contains("comments"));
    }

    #[test]
    fn arguments() {
        let opts = parse_args(&["--backend".into(), "/api/elyra/activity/".into()]).unwrap();
        assert_eq!(opts.backend.as_deref(), Some("/api/elyra/activity"));
        assert!(parse_args(&["--backend".into()]).is_err());
        assert!(parse_args(&["--view".into()]).is_err());
    }
}
