//! `rata make:resource <Model>` — the base tier of RFC 0001: the five resource
//! commands, their input/query types, validation, domain events and tests, for
//! a `#[derive(Model)]` struct that already exists.
//!
//! The model is read with `syn`, so the generated code matches its fields
//! exactly. Everything is checked before anything is written: a missing model,
//! a missing derive or a missing dependency stops the command with the exact
//! fix, and no file is touched. rata still never edits `main.rs` or
//! `Cargo.toml` — the registry (see [`crate::resource`]) keeps the wiring to a
//! one-time step.

use std::path::{Path, PathBuf};

use quote::ToTokens;

use crate::config::Config;
use crate::make::{pascal, plural, snake};
use crate::resource::{self, Layout};
use crate::resource_generate as generate;
use crate::resource_views as views;

/// Rows per page when the frontend doesn't ask, and the most it may ask for.
const PER_PAGE: i64 = 25;
const MAX_PER_PAGE: i64 = 100;

/// Derives the generated code relies on, and why — printed when one is missing.
const NEEDED_DERIVES: &[(&str, &str)] = &[
    ("Default", "`store` starts from `Model::default()`"),
    ("Clone", "the domain events carry a copy"),
    ("Serialize", "commands return it"),
    ("Deserialize", "the tests read it back"),
    ("Type", "codegen types it for the frontend (`specta::Type`)"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Text,
    Int,
    Float,
    Bool,
    /// Anything else (a `cast` type, `serde_json::Value`, …): no type rule.
    Other,
}

/// What a field holds, beyond its Rust type — known for `--generate`d fields,
/// `Plain` for a model read from source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Format {
    Plain,
    /// `string`: a `VARCHAR(255)`.
    Short,
    /// `text`
    Long,
    Email,
    /// ISO `YYYY-MM-DD`
    Date,
    /// `references:Model` — a foreign key.
    Reference,
    /// `user` — a person on the Laravel backend (RFC 0096): a user's id,
    /// picked from `Route::elyraPeople()`, shown by name.
    Person,
    /// `team` — a team on the Laravel backend (RFC 0102): its key, picked
    /// from `Route::elyraTeams()`, shown by name, taken by one of it.
    Team,
    /// `file` — a file on the Laravel backend (RFC 0009): the record has its
    /// name, the commands take a `ChosenFile`, and one downloads it.
    File,
}

/// A list's filter on a field (RFC 0069), by what the field holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Filter {
    /// Contains the text, ignoring case.
    Text,
    /// Days from, to.
    Dates,
    /// A number from, to.
    Range,
    /// Yes, no, or both.
    Flag,
    /// One of these parents, by their keys (RFC 0083).
    Keys,
    /// `overdue`, `today`, `week` or `none` (RFC 0106), by the server.
    Due,
    /// A stage's key, `open` or `closed` (RFC 0107), by the server.
    Stage,
}

/// What a Laravel controller's `updateMany` answers a set of many rows with
/// (RFC 0086): the package's `elyraUpdateMany`, with the columns a patch
/// sets and their rules, each only when given.
pub(crate) fn update_many_hint(m: &ModelInfo) -> String {
    let fields: Vec<&Field> = m.editable.iter().filter(|f| patchable(f)).collect();
    let rules: String = fields
        .iter()
        .map(|f| {
            // A patch gives some fields: each is checked only when given.
            let rule = rules(f, &m.table).replace("{except}", "");
            format!("            '{}' => 'sometimes|{rule}',\n", f.column)
        })
        .collect();
    let columns = fields
        .iter()
        .map(|f| format!("'{}'", f.column))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "public function updateMany(Request $request)\n{{\n    \
         return {}::query()->elyraUpdateMany($request, [\n        \
         'rules' => [\n{rules}        ],\n        \
         'columns' => [{columns}],\n    ]);\n}}\n",
        m.name
    )
}

/// What a Laravel controller's `index` answers a `--backend` list with
/// (RFC 0071): the package's `elyraList`, with the search, the sort and the
/// filters this resource's list sends.
pub(crate) fn elyra_list_hint(m: &ModelInfo) -> String {
    let quoted = |items: Vec<String>| {
        items
            .iter()
            .map(|c| format!("'{c}'"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let search = quoted(
        m.editable
            .iter()
            .filter(|f| f.filter() == Some(Filter::Text))
            .map(|f| f.column.clone())
            .collect(),
    );
    let sort = quoted(m.columns.clone());
    let mut filters = filtered_fields(m)
        .iter()
        .map(|(f, kind)| {
            let kind = match kind {
                Filter::Text => "text",
                Filter::Dates => "dates",
                Filter::Range => "range",
                Filter::Flag | Filter::Keys => "options",
                Filter::Due => "due",
                Filter::Stage => "stage",
            };
            format!("'{}' => '{kind}'", f.column)
        })
        .collect::<Vec<_>>();
    // Waiting for me (RFC 0098): the list by its approvals.
    if m.approval {
        filters.push("'approval' => 'approval'".to_string());
    }
    let filters = filters.join(", ");
    // What the list may be grouped by (RFC 0074): what it filters by.
    let groups = quoted(
        filtered_fields(m)
            .iter()
            .map(|(f, _)| f.column.clone())
            .collect(),
    );
    // The board (RFC 0108): each stage's page and count, on `board=1`.
    let board = match m.editable.iter().find(|f| f.is_stage()) {
        Some(_) if m.board => "      'board' => 'stage',\n".to_string(),
        _ => String::new(),
    };
    format!(
        "  // {}Controller@index\n  \
         return {}::query()->elyraList($request, [\n      \
         'search' => [{search}],\n      \
         'sort' => [{sort}],\n      \
         'filters' => [{filters}],\n      \
         'groups' => [{groups}],\n\
         {board}  \
         ]);\n",
        m.name, m.name
    )
}

/// The fields a list filters by, and how (RFC 0069).
pub(crate) fn filtered_fields(m: &ModelInfo) -> Vec<(&Field, Filter)> {
    m.editable
        .iter()
        .filter_map(|f| f.filter().map(|kind| (f, kind)))
        .collect()
}

/// A list query's filters, as generated code: the `use` of the filter
/// types (from `elyra::db::filter` over the app's database, `elyra::filter`
/// over a Laravel backend), the query's field, and the struct.
pub(crate) struct FiltersParts {
    pub(crate) uses: String,
    pub(crate) field: String,
    pub(crate) strukt: String,
}

/// The filters struct of `m`'s list (RFC 0069, RFC 0071), or `None` when it
/// has nothing to filter by. A field the struct doesn't have is dropped by
/// serde, so a filter from the frontend on anything else never reaches the
/// query.
pub(crate) fn filters_parts(m: &ModelInfo, ty: &str, from: &str) -> Option<FiltersParts> {
    let filtered = filtered_fields(m);
    if filtered.is_empty() && !m.approval {
        return None;
    }
    let mut uses = Vec::new();
    if filtered.iter().any(|(_, k)| *k == Filter::Dates) {
        uses.push("Dates");
    }
    if filtered.iter().any(|(_, k)| *k == Filter::Range) {
        uses.push("Range");
    }
    let uses = match uses.as_slice() {
        [] => String::new(),
        [one] => format!("use {from}::{one};\n"),
        many => format!("use {from}::{{{}}};\n", many.join(", ")),
    };
    let fields: String = filtered
        .iter()
        .map(|(f, kind)| {
            let ty = match kind {
                Filter::Text => "String".to_string(),
                Filter::Dates => "Dates".to_string(),
                Filter::Range if f.kind == Kind::Float => "Range<f64>".to_string(),
                Filter::Range => "Range<i64>".to_string(),
                Filter::Flag => "Vec<bool>".to_string(),
                // `overdue`, `today`, `week`, `none` (RFC 0106); a stage's
                // key, `open`, `closed` (RFC 0107).
                Filter::Due | Filter::Stage => "Vec<String>".to_string(),
                // The parents' keys, as the field holds one.
                Filter::Keys => format!(
                    "Vec<{}>",
                    f.ty.strip_prefix("Option<")
                        .and_then(|t| t.strip_suffix('>'))
                        .unwrap_or(&f.ty)
                ),
            };
            let rename = if f.column != f.name {
                format!("    #[serde(rename = \"{}\")]\n", f.column)
            } else {
                String::new()
            };
            format!("{rename}    pub {}: Option<{ty}>,\n", f.name)
        })
        .collect();
    // An approval (RFC 0098), over the backend: `mine` (waiting for the
    // user), `waiting`, `approved`, `declined` or `none`.
    let fields = if m.approval {
        format!(
            "{fields}    /// The record's approval (RFC 0098): `mine`, `waiting`, `approved`,\n    \
             /// `declined` or `none`.\n    pub approval: Option<Vec<String>>,\n"
        )
    } else {
        fields
    };
    Some(FiltersParts {
        uses,
        field: format!("    /// The list's filters, by column (RFC 0069).\n    pub filters: Option<{ty}Filters>,\n"),
        strukt: format!(
            "\n/// The list's filters (RFC 0069): one a filterable column, each optional.\n\
             /// Anything else the frontend sends is dropped here.\n\
             #[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]\n\
             #[serde(default)]\n\
             pub struct {ty}Filters {{\n{fields}}}\n"
        ),
    })
}

impl Field {
    /// The filter the list has on this field: none on a reference or a file,
    /// whose values the list doesn't show as such.
    pub(crate) fn filter(&self) -> Option<Filter> {
        // Due by (RFC 0106): overdue, today, this week, no date.
        if self.due {
            return Some(Filter::Due);
        }
        // A record's stage (RFC 0107): its stages, `_open` or `_closed`.
        if self.is_stage() {
            return Some(Filter::Stage);
        }
        match (self.kind, self.format) {
            // A parent with its own resource: picked by searching it (RFC 0083).
            (_, Format::Reference)
                if self.references.as_ref().is_some_and(|r| r.view.is_some()) =>
            {
                Some(Filter::Keys)
            }
            // A person: picked by searching the people (RFC 0096).
            (_, Format::Person | Format::Team) => Some(Filter::Keys),
            (_, Format::File | Format::Reference) => None,
            (Kind::Text, Format::Date) => Some(Filter::Dates),
            (Kind::Text, _) => Some(Filter::Text),
            (Kind::Int | Kind::Float, _) => Some(Filter::Range),
            (Kind::Bool, _) => Some(Filter::Flag),
            (Kind::Other, _) => None,
        }
    }

    /// A `file` field: not in the JSON input, sent as a multipart part.
    pub(crate) fn is_file(&self) -> bool {
        self.format == Format::File
    }

    /// A `user` field: a person, picked from the people (RFC 0096).
    pub(crate) fn is_person(&self) -> bool {
        self.format == Format::Person
    }

    /// A `team` field (RFC 0102): a team's key, named by the teams.
    pub(crate) fn is_team(&self) -> bool {
        self.format == Format::Team
    }

    /// A `stage(...)` field (RFC 0107): moved by the server's rules, not typed.
    pub(crate) fn is_stage(&self) -> bool {
        !self.stages.is_empty()
    }

    /// Its editor in a list edited in place (RFC 0078, `--inline`): not a
    /// file, a parent, long text or JSON.
    pub(crate) fn edit(&self) -> Option<&'static str> {
        // A stage moves by its button, by the server's rules (RFC 0107).
        if self.is_stage() {
            return None;
        }
        match (self.kind, self.format) {
            (
                _,
                Format::File | Format::Reference | Format::Person | Format::Team | Format::Long,
            ) => None,
            (Kind::Text, Format::Date) => Some("date"),
            (Kind::Text, _) => Some("text"),
            (Kind::Int | Kind::Float, _) => Some("number"),
            (Kind::Bool, _) => Some("boolean"),
            (Kind::Other, _) => None,
        }
    }
}

/// The parent a `references:Model` field points at.
#[derive(Debug)]
pub(crate) struct Reference {
    /// `Team`
    pub(crate) model: String,
    /// `crate::resources::team::Team`'s module
    pub(crate) module: String,
    pub(crate) table: String,
    pub(crate) pk: String,
    /// The parent's own model, when its table comes from no generated
    /// migration — the tests then create it from this.
    pub(crate) mirror: Option<Box<ModelInfo>>,
    /// The parent's own resource, when it has one to search and show: the
    /// form picks the parent in a Combobox and the detail view links to it.
    pub(crate) view: Option<ParentView>,
}

/// What the views need of a parent with its own resource.
#[derive(Debug, Clone)]
pub(crate) struct ParentView {
    /// `teams`: `teams_index`, `teams_show`, `/teams/{id}`.
    pub(crate) plural: String,
    /// The field that names one: its first text field, or the key.
    pub(crate) label: String,
}

impl ParentView {
    /// The parent's resource, if `src/resources/<module>/commands.rs` has
    /// its `_index` and `_show` commands.
    pub(crate) fn find(src: &Path, parent: &ModelInfo) -> Option<ParentView> {
        let n = names(&parent.name);
        let commands =
            std::fs::read_to_string(src.join("resources").join(&n.module).join("commands.rs"))
                .ok()?;
        let has =
            |command: &str| commands.contains(&format!("pub async fn {}_{command}(", n.plural));
        if !(has("index") && has("show")) {
            return None;
        }
        let text = |f: &&Field| f.kind == Kind::Text && f.format != Format::File;
        let label = parent
            .editable
            .iter()
            .filter(text)
            .find(|f| !f.nullable)
            .or_else(|| parent.editable.iter().find(text))
            .map_or_else(|| parent.pk.clone(), |f| f.name.clone());
        Some(ParentView {
            plural: n.plural,
            label,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) column: String,
    pub(crate) kind: Kind,
    /// `Option<T>` on the model.
    pub(crate) nullable: bool,
    /// The Rust type, without the `Option`.
    pub(crate) ty: String,
    pub(crate) format: Format,
    pub(crate) unique: bool,
    pub(crate) index: bool,
    /// `=value` from the field list, as typed.
    pub(crate) default: Option<String>,
    pub(crate) references: Option<Reference>,
    /// `due` (RFC 0106): a date the record's work is due by, over the
    /// backend: its badge, the list's `due` filter, *Overdue*.
    pub(crate) due: bool,
    /// `stage(new,open,solved)` (RFC 0107): the record's stages over the
    /// backend, in order; empty for any other field.
    pub(crate) stages: Vec<String>,
}

impl Field {
    /// A field as read from a model's source: only its name and type are known.
    fn plain(name: String, column: String, kind: Kind, nullable: bool, ty: String) -> Self {
        Field {
            name,
            column,
            kind,
            nullable,
            ty,
            format: Format::Plain,
            unique: false,
            index: false,
            default: None,
            references: None,
            due: false,
            stages: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ModelInfo {
    pub(crate) name: String,
    /// `crate::customer`, for the `use`.
    pub(crate) module: String,
    pub(crate) table: String,
    pub(crate) pk: String,
    pub(crate) timestamps: bool,
    pub(crate) soft_deletes: bool,
    /// `#[model(history)]` (RFC 0089), or `--history`: each write kept.
    pub(crate) history: bool,
    /// `#[model(comments)]` (RFC 0092), or `--comments`: a record's comments.
    pub(crate) comments: bool,
    /// `#[model(reminders)]` (RFC 0095), or `--remind`: a user's reminders on a record.
    pub(crate) reminders: bool,
    /// `--watch` (RFC 0094), over Laravel: a record's watchers.
    pub(crate) watch: bool,
    /// `--approval` (RFC 0097), over Laravel: a record sent to someone to approve.
    pub(crate) approval: bool,
    /// `--board` (RFC 0108), over Laravel with a stage: the list as a board.
    pub(crate) board: bool,
    /// What a form may set: not the key, timestamps or relations.
    pub(crate) editable: Vec<Field>,
    /// Every stored column, for the sort allowlist.
    pub(crate) columns: Vec<String>,
    /// Written by `--generate`: its table comes from its own migration.
    pub(crate) generated: bool,
}

#[derive(Debug)]
struct Options {
    model: String,
    force: bool,
    dry_run: bool,
    abilities: bool,
    view: bool,
    generate: bool,
    /// `--generate`'s field list.
    fields: Vec<String>,
    /// `--backend /api/customers`: the data is on a Laravel backend (RFC 0005).
    backend: Option<String>,
    /// `--presence`: the views show who else has a record open (RFC 0015).
    presence: bool,
    /// `--watch`: a record watched, its watchers told (RFC 0094).
    watch: bool,
    /// `--approval`: a record sent to someone to approve (RFC 0097).
    approval: bool,
    /// `--board`: the list by its stages, as a board (RFC 0108).
    board: bool,
    /// `--inline`: the list's cells are edited where they are (RFC 0078).
    inline: bool,
    /// `--history`: each write kept, and shown on the detail view (RFC 0089).
    history: bool,
    /// `--comments`: a record's comments, on the detail view (RFC 0092).
    comments: bool,
    /// `--remind`: a user's reminders on a record, in its header (RFC 0095).
    remind: bool,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let usage = "usage: rata make:resource <Model> [--view | --generate <fields>] [--backend /api/<plural>] [--presence] [--inline] [--history] [--comments] [--watch] [--remind] [--approval] [--board] [--force] [--dry-run] [--no-abilities]";
    let mut model = None;
    let mut opts = Options {
        model: String::new(),
        force: false,
        dry_run: false,
        abilities: true,
        view: false,
        generate: false,
        fields: Vec::new(),
        backend: None,
        presence: false,
        watch: false,
        approval: false,
        board: false,
        inline: false,
        history: false,
        comments: false,
        remind: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--backend" => {
                let path = args
                    .next()
                    .ok_or(format!("--backend needs the API path\n{usage}"))?;
                if !path.starts_with('/') || path.contains(['?', '#']) {
                    return Err(format!(
                        "--backend takes the API path, like `/api/customers` — not `{path}`"
                    ));
                }
                opts.backend = Some(path.trim_end_matches('/').to_owned());
            }
            "--force" => opts.force = true,
            "--dry-run" => opts.dry_run = true,
            "--no-abilities" => opts.abilities = false,
            "--view" => opts.view = true,
            "--presence" => opts.presence = true,
            "--watch" => opts.watch = true,
            "--approval" => opts.approval = true,
            "--board" => opts.board = true,
            "--inline" => opts.inline = true,
            "--history" => opts.history = true,
            "--comments" => opts.comments = true,
            "--remind" => opts.remind = true,
            // Everything: the model and its migration, and the views.
            "--generate" => {
                opts.generate = true;
                opts.view = true;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown flag `{flag}`\n{usage}")),
            name if model.is_none() => model = Some(name.to_string()),
            field => opts.fields.push(field.to_string()),
        }
    }
    if opts.backend.is_some() && !opts.generate {
        return Err(format!(
            "--backend goes with `--generate <fields>`: the fields say what the API answers\n{usage}"
        ));
    }
    if opts.approval && opts.backend.is_none() {
        return Err(format!(
            "--approval is between two people over Laravel: it goes with `--backend`\n{usage}"
        ));
    }
    if opts.board && opts.backend.is_none() {
        return Err(format!(
            "--board is a list by its stages over Laravel: it goes with `--backend` and a `stage(...)` field\n{usage}"
        ));
    }
    if opts.watch && opts.backend.is_none() {
        return Err(format!(
            "--watch tells a record's watchers through Laravel's notifications: it goes with `--backend`\n{usage}"
        ));
    }
    if opts.presence && opts.backend.is_none() {
        return Err(format!(
            "--presence joins Laravel's presence channels: it goes with `--backend`\n{usage}"
        ));
    }
    if opts.inline && !opts.view {
        return Err(format!(
            "--inline edits the list's cells: it goes with `--view` or `--generate`\n{usage}"
        ));
    }
    if !opts.fields.is_empty() && !opts.generate {
        return Err(format!(
            "unexpected argument `{}` — fields go with `--generate`\n{usage}",
            opts.fields[0]
        ));
    }
    opts.model = pascal(&model.ok_or(usage)?);
    if opts.model.is_empty() {
        return Err("the model name must contain letters".into());
    }
    Ok(opts)
}

// ---------------------------------------------------------------------------
// Reading the model
// ---------------------------------------------------------------------------

pub(crate) fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `src/a/b.rs` -> `crate::a::b`; `src/a/mod.rs` -> `crate::a`; `src/main.rs` -> `crate`.
pub(crate) fn module_path(src: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(src).unwrap_or(file);
    let mut parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if let Some(last) = parts.pop() {
        let stem = last.trim_end_matches(".rs");
        if !matches!(stem, "mod" | "main" | "lib") {
            parts.push(stem.to_string());
        }
    }
    // A generated model lives in a private `model` module, re-exported by its
    // resource: `crate::resources::team::Team`.
    if parts.len() == 3 && parts[0] == "resources" && parts[2] == "model" {
        parts.pop();
    }
    std::iter::once("crate".to_string())
        .chain(parts)
        .collect::<Vec<_>>()
        .join("::")
}

pub(crate) fn derives(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut out = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident("derive")) {
        let _ = attr.parse_nested_meta(|meta| {
            if let Some(last) = meta.path.segments.last() {
                out.push(last.ident.to_string());
            }
            Ok(())
        });
    }
    out
}

fn type_text(ty: &syn::Type) -> String {
    ty.to_token_stream()
        .to_string()
        .replace(" :: ", "::")
        .replace(":: ", "::")
        .replace(" <", "<")
        .replace("< ", "<")
        .replace(" >", ">")
        .replace(" ,", ",")
}

/// `Option<T>` -> `Some(T)`.
fn option_inner(ty: &syn::Type) -> Option<&syn::Type> {
    let syn::Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }
    match &last.arguments {
        syn::PathArguments::AngleBracketed(args) => match args.args.first()? {
            syn::GenericArgument::Type(inner) => Some(inner),
            _ => None,
        },
        _ => None,
    }
}

fn kind_of(ty: &syn::Type) -> Kind {
    match type_text(ty).as_str() {
        "String" => Kind::Text,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "isize" | "usize" => {
            Kind::Int
        }
        "f32" | "f64" => Kind::Float,
        "bool" => Kind::Bool,
        _ => Kind::Other,
    }
}

const RELATIONS: &[&str] = &["has_many", "has_one", "belongs_to", "belongs_to_many"];

/// Read `#[model(..)]` on the struct and its fields into a [`ModelInfo`].
pub(crate) fn model_info(item: &syn::ItemStruct, module: String) -> Result<ModelInfo, String> {
    let name = item.ident.to_string();
    // The derive's own default table name.
    let mut table = name.to_lowercase();
    let mut timestamps = false;
    let mut soft_deletes = false;
    let mut history = false;
    let mut comments = false;
    let mut reminders = false;
    for attr in item.attrs.iter().filter(|a| a.path().is_ident("model")) {
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("table") {
                let lit: syn::LitStr = meta.value()?.parse()?;
                table = lit.value();
            } else if meta.path.is_ident("timestamps") {
                timestamps = true;
            } else if meta.path.is_ident("soft_deletes") {
                soft_deletes = true;
            } else if meta.path.is_ident("history") {
                history = true;
            } else if meta.path.is_ident("comments") {
                comments = true;
            } else if meta.path.is_ident("reminders") {
                reminders = true;
            } else if meta.input.peek(syn::Token![=]) {
                let _: syn::Expr = meta.value()?.parse()?;
            } else if meta.input.peek(syn::token::Paren) {
                let _ = meta.parse_nested_meta(|inner| {
                    if inner.input.peek(syn::Token![=]) {
                        let _: syn::Expr = inner.value()?.parse()?;
                    }
                    Ok(())
                });
            }
            Ok(())
        });
    }

    let syn::Fields::Named(fields) = &item.fields else {
        return Err(format!("`{name}` must be a struct with named fields"));
    };
    let mut pk = None;
    let mut editable = Vec::new();
    let mut columns = Vec::new();
    for field in &fields.named {
        let ident = field.ident.as_ref().expect("named").to_string();
        let ident = ident.trim_start_matches("r#").to_string();
        let mut column = ident.clone();
        let mut is_pk = false;
        let mut relation = false;
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("model")) {
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("id") {
                    is_pk = true;
                } else if meta.path.is_ident("column") {
                    let lit: syn::LitStr = meta.value()?.parse()?;
                    column = lit.value();
                } else if RELATIONS.iter().any(|r| meta.path.is_ident(r)) {
                    relation = true;
                    if meta.input.peek(syn::token::Paren) {
                        let _ = meta.parse_nested_meta(|inner| {
                            if inner.input.peek(syn::Token![=]) {
                                let _: syn::Expr = inner.value()?.parse()?;
                            }
                            Ok(())
                        });
                    }
                } else if meta.input.peek(syn::Token![=]) {
                    let _: syn::Expr = meta.value()?.parse()?;
                }
                Ok(())
            });
        }
        if relation {
            continue;
        }
        // Without an explicit `#[model(id)]`, the derive's key is `id`.
        if is_pk || (pk.is_none() && ident == "id" && !fields_have_explicit_id(fields)) {
            if type_text(&field.ty) != "i64" {
                return Err(format!(
                    "`{name}.{ident}` is the primary key, and make:resource needs it to be `i64`"
                ));
            }
            pk = Some(column.clone());
            columns.push(column);
            continue;
        }
        // Sorting by the trash marker means nothing: trashed rows aren't listed.
        if !(soft_deletes && column == "deleted_at") {
            columns.push(column.clone());
        }
        let managed = (timestamps && matches!(column.as_str(), "created_at" | "updated_at"))
            || (soft_deletes && column == "deleted_at");
        if managed {
            continue;
        }
        let (nullable, inner) = match option_inner(&field.ty) {
            Some(inner) => (true, inner),
            None => (false, &field.ty),
        };
        editable.push(Field::plain(
            ident,
            column,
            kind_of(inner),
            nullable,
            type_text(inner),
        ));
    }
    let pk =
        pk.ok_or_else(|| format!("`{name}` has no primary key (`id: i64` or `#[model(id)]`)"))?;
    if editable.is_empty() {
        return Err(format!("`{name}` has no fields a form could set"));
    }
    Ok(ModelInfo {
        name,
        module,
        table,
        pk,
        timestamps,
        soft_deletes,
        history,
        comments,
        reminders,
        watch: false,
        approval: false,
        board: false,
        editable,
        columns,
        generated: false,
    })
}

fn fields_have_explicit_id(fields: &syn::FieldsNamed) -> bool {
    fields.named.iter().any(|f| {
        f.attrs
            .iter()
            .filter(|a| a.path().is_ident("model"))
            .any(|a| {
                let mut found = false;
                let _ = a.parse_nested_meta(|meta| {
                    if meta.path.is_ident("id") {
                        found = true;
                    } else if meta.input.peek(syn::Token![=]) {
                        let _: syn::Expr = meta.value()?.parse()?;
                    } else if meta.input.peek(syn::token::Paren) {
                        let _ = meta.parse_nested_meta(|inner| {
                            if inner.input.peek(syn::Token![=]) {
                                let _: syn::Expr = inner.value()?.parse()?;
                            }
                            Ok(())
                        });
                    }
                    Ok(())
                });
                found
            })
    })
}

/// A resource made with `--generate` owns its model, migration and seeder,
/// and its field list says more than the struct does (formats, `unique`,
/// references). Rebuilding it from the struct would drop all that — and its
/// `mod.rs` would stop declaring the model — so it's refused.
fn refuse_generated(src: &Path, model: &ModelInfo) -> Result<(), String> {
    let module = snake(&model.name);
    let generated = model.module == format!("crate::resources::{module}")
        && src
            .join("resources")
            .join(&module)
            .join("migration.rs")
            .is_file();
    if generated {
        return Err(format!(
            "`{}` was made with `--generate` — regenerate it the same way, with its field \
             list and `--force` (`rata make:resource {} --generate <fields> --force`); \
             the migration keeps its version",
            model.name, model.name
        ));
    }
    Ok(())
}

/// The file declaring `#[derive(Model)] struct <name>` under `src/`, if any.
fn model_file(src: &Path, name: &str) -> Option<PathBuf> {
    let mut files = Vec::new();
    rust_files(src, &mut files);
    files.into_iter().find(|file| {
        let Ok(text) = std::fs::read_to_string(file) else {
            return false;
        };
        text.contains(name)
            && syn::parse_file(&text).is_ok_and(|parsed| {
                parsed.items.iter().any(|item| {
                    matches!(item, syn::Item::Struct(s)
                        if s.ident == name && derives(&s.attrs).iter().any(|d| d == "Model"))
                })
            })
    })
}

/// Find `struct <name>` with `#[derive(Model)]` under `src/`.
pub(crate) fn find_model(src: &Path, name: &str) -> Result<ModelInfo, String> {
    let mut files = Vec::new();
    rust_files(src, &mut files);
    let mut found = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        if !text.contains(name) {
            continue;
        }
        let Ok(parsed) = syn::parse_file(&text) else {
            continue;
        };
        for item in parsed.items {
            if let syn::Item::Struct(item) = item {
                if item.ident == name && derives(&item.attrs).iter().any(|d| d == "Model") {
                    found.push((file.clone(), item));
                }
            }
        }
    }
    let (file, item) = match found.len() {
        0 => {
            return Err(format!(
                "no `#[derive(Model)] struct {name}` under {} — create it first \
                 (`rata make:model {name}`), or scaffold everything with \
                 `rata make:resource {name} --generate <fields>`",
                src.display()
            ))
        }
        1 => found.remove(0),
        _ => {
            let files: Vec<String> = found.iter().map(|(f, _)| f.display().to_string()).collect();
            return Err(format!(
                "`{name}` is a Model in more than one file: {}",
                files.join(", ")
            ));
        }
    };

    let have = derives(&item.attrs);
    let missing: Vec<String> = NEEDED_DERIVES
        .iter()
        .filter(|(d, _)| !have.iter().any(|h| h == d))
        .map(|(d, why)| format!("  {d:<12} {why}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "`{name}` ({}) is missing derives the resource needs:\n{}",
            file.display(),
            missing.join("\n")
        ));
    }
    model_info(&item, module_path(src, &file))
}

// ---------------------------------------------------------------------------
// Prerequisites in Cargo.toml
// ---------------------------------------------------------------------------

/// Whether the frontend's `package.json` depends on `@elyra/ui`.
fn has_elyra_ui(package_json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(package_json)
        .ok()
        .is_some_and(|json| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|section| json[section].get("@elyra/ui").is_some())
        })
}

/// What `--presence` needs besides the views: the app's list of channels,
/// and Laravel's rule for them (RFC 0015).
fn presence_hint(plural: &str) -> String {
    format!(
        "The views show who else has a {plural} record open. On the Backend (it needs broadcasting):\n  \
         .presence([\"{plural}.*\"])\n\
         and in Laravel's routes/channels.php — what it returns is what the others see:\n  \
         Broadcast::channel('{plural}.{{id}}', fn ($user, $id) => ['id' => $user->id, 'name' => $user->name]);"
    )
}

/// Whether the frontend has `@elyra/ui` installed, but one from before
/// `component`. Not installed (no `npm install` yet) isn't lacking.
fn installed_ui_lacks(frontend: &Path, component: &str) -> bool {
    let ui = frontend.join("node_modules/@elyra/ui/src");
    ui.is_dir() && !ui.join(format!("{component}.svelte")).exists()
}

/// The lines `Cargo.toml` still needs, or empty. Read-only.
fn missing_dependencies(manifest: &str, backend: bool, files: bool) -> Vec<String> {
    let Ok(doc) = manifest.parse::<toml::Table>() else {
        return vec!["(Cargo.toml doesn't parse)".into()];
    };
    let deps = doc.get("dependencies").and_then(|d| d.as_table());
    let dev = doc.get("dev-dependencies").and_then(|d| d.as_table());
    let dep = |name: &str| {
        deps.and_then(|d| d.get(name))
            .or_else(|| dev.and_then(|d| d.get(name)))
    };
    let features = |value: Option<&toml::Value>| -> Vec<String> {
        value
            .and_then(|v| v.get("features"))
            .and_then(|f| f.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut missing = Vec::new();
    if !features(deps.and_then(|d| d.get("elyra")))
        .iter()
        .any(|f| f == "database")
    {
        missing.push(if backend {
            "[dependencies] elyra: add `features = [\"database\"]`".into()
        } else {
            // Every write seen (RFC 0043): raw SQL re-runs the live lists too.
            "[dependencies] elyra: add `features = [\"database\"]` (and `.database(url).capture_changes()` on the App)"
                .into()
        });
    }
    if backend
        && !features(deps.and_then(|d| d.get("elyra")))
            .iter()
            .any(|f| f == "backend")
    {
        missing.push(
            "[dependencies] elyra: add `\"backend\"` to its features (and a `.backend(Backend::new(url))` on the App)"
                .into(),
        );
    }
    // A `file` field's views open the file dialogs.
    if files
        && !features(deps.and_then(|d| d.get("elyra")))
            .iter()
            .any(|f| f == "system")
    {
        missing.push(
            "[dependencies] elyra: add `\"system\"` to its features (a `file` field's views use the file dialogs)"
                .into(),
        );
    }
    if dep("serde_json").is_none() {
        missing.push("[dependencies] serde_json = \"1\"".into());
    }
    let tokio = features(dep("tokio"));
    if dep("tokio").is_none() || !tokio.iter().any(|f| f == "macros" || f == "full") {
        missing.push(
            "[dev-dependencies] tokio = { version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }"
                .into(),
        );
    }
    missing
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

pub(crate) struct Names {
    /// `Customer`
    pub(crate) ty: String,
    /// `customer` — the folder and module
    pub(crate) module: String,
    /// `customers` — the command prefix and ability namespace
    pub(crate) plural: String,
    /// `customer` in messages
    pub(crate) human: String,
}

pub(crate) fn names(model: &str) -> Names {
    let module = snake(model);
    Names {
        ty: model.to_string(),
        plural: plural(&module),
        human: module.replace('_', " "),
        module,
    }
}

/// Whether the form must send the field. A JSON (`Other`) field isn't: its
/// empty value would fail `required`, and a missing one keeps what's there.
pub(crate) fn is_required(field: &Field) -> bool {
    !field.nullable && field.kind != Kind::Other
}

/// The validation rules for a field. A `unique` rule ends in `{except}`, which
/// the generated `rules(id)` fills with `,<id>` on update so the row being
/// saved doesn't collide with itself.
fn rules(field: &Field, table: &str) -> String {
    let presence = if !is_required(field) {
        "nullable"
    } else {
        "required"
    };
    let ty = match (field.kind, field.format) {
        (_, Format::Short) => "|string|max:255".to_string(),
        (_, Format::Long) => "|string".to_string(),
        (_, Format::Email) => "|email|max:255".to_string(),
        (_, Format::Date) => "|date".to_string(),
        // 20 MB, in Laravel's kilobytes.
        (_, Format::File) => "|file|max:20480".to_string(),
        (_, Format::Reference) => {
            let r = field.references.as_ref().expect("a reference");
            format!("|integer|exists:{},{}", r.table, r.pk)
        }
        (_, Format::Person) => "|exists:users,id".to_string(),
        // The app's teams are its own table, or the package's.
        (_, Format::Team) => "|string|max:100".to_string(),
        (Kind::Text, _) => "|string".to_string(),
        (Kind::Int, _) => "|integer".to_string(),
        (Kind::Float, _) => "|numeric".to_string(),
        (Kind::Bool, _) => "|boolean".to_string(),
        (Kind::Other, _) => String::new(),
    };
    let unique = if field.unique {
        format!("|unique:{table},{}{{except}}", field.column)
    } else {
        String::new()
    };
    format!("{presence}{ty}{unique}")
}

fn quoted_list(items: &[String]) -> String {
    items
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `Create<Plural>Table`, the migration's struct.
pub(crate) fn migration_struct(n: &Names) -> String {
    format!("Create{}Table", pascal(&n.plural))
}

fn render_mod(m: &ModelInfo, n: &Names, abilities: bool, backend: Option<&str>) -> String {
    let p = &n.plural;
    let (modules, uses, migrations, seeders) = if backend.is_some() {
        // The table is the server's: nothing to migrate or seed here.
        (
            "mod commands;\nmod model;\n",
            format!("pub use commands::*;\npub use model::{};\n", n.ty),
            "Vec::new()".to_string(),
            "Vec::new()".to_string(),
        )
    } else if m.generated {
        (
            "mod commands;\nmod migration;\nmod model;\nmod seeder;\n",
            format!("pub use commands::*;\npub use model::{};\n", n.ty),
            format!("vec![Box::new(migration::{})]", migration_struct(n)),
            format!("vec![Box::new(seeder::{}Seeder)]", n.ty),
        )
    } else {
        (
            "mod commands;\n",
            "pub use commands::*;\n".to_string(),
            "Vec::new()".to_string(),
            "Vec::new()".to_string(),
        )
    };
    let ability_list = if abilities {
        format!("&[\n    \"{p}.view\",\n    \"{p}.create\",\n    \"{p}.update\",\n    \"{p}.delete\",\n]")
    } else {
        "&[]".into()
    };
    // Over the backend: the channel Laravel announces its changes on (RFC
    // 0006), and what its writes saved offline do once sent (RFC 0007).
    let follows = match backend {
        Some(path) => format!(
            "\n/// The Laravel channels it follows (RFC 0006): an event on\n\
             /// `private-{channel}` re-runs the open lists that read its API. The app\n\
             /// listens with `.broadcasting(…).follow_all(resources::follows())` on its\n\
             /// `Backend`.\n\
             pub const FOLLOWS: &[(&str, &str)] = &[(\"{channel}\", commands::PATH)];\n\
             \n/// A write saved while offline reached the server (RFC 0007): this\n\
             /// resource's event, now. `resources::outbox_sent` hands each one on.\n\
             pub async fn outbox_sent(\n    ctx: elyra::Ctx,\n    sent: &elyra::offline::OutboxSent,\n) -> elyra::Result<()> {{\n    commands::outbox_sent(ctx, sent).await\n}}\n",
            channel = crate::resource_backend::channel(path),
        ),
        None => String::new(),
    };
    format!(
        r#"//! The `{ty}` resource — generated by `rata make:resource`, and yours to change.
//! rata lists it in `../mod.rs`; this file says what it contributes.

{modules}#[cfg(test)]
mod tests;

{uses}
/// The abilities its commands require. They're denied until the app grants
/// them — `.allow_abilities(resources::abilities())` grants every resource's.
pub const ABILITIES: &[&str] = {ability_list};
{follows}
pub fn commands() -> Vec<Box<dyn elyra::Command>> {{
    elyra::commands![
        {p}_index,
        {p}_show,
        {p}_store,
        {p}_update,
        {p}_update_many,
        {p}_destroy,
        {p}_destroy_many,
{restore_many_command}{history_command}{comments_command}{watch_command}{reminders_command}{approval_command}{people_command}{teams_command}{stage_command}{downloads}    ]
}}

pub fn migrations() -> Vec<Box<dyn elyra::db::RustMigration>> {{
    {migrations}
}}

pub fn seeders() -> Vec<Box<dyn elyra::seeder::Seeder>> {{
    {seeders}
}}
"#,
        ty = n.ty,
        comments_command = if m.comments {
            format!(
                "        {0}_comments,\n        {0}_comment,\n        {0}_comment_edit,\n        {0}_comment_delete,\n{1}",
                n.plural,
                if backend.is_some() {
                    format!("        {}_comment_people,\n", n.plural)
                } else {
                    String::new()
                }
            )
        } else {
            String::new()
        },
        approval_command = if m.approval {
            format!(
                "        {0}_approval,\n        {0}_ask_approval,\n        {0}_approve,\n        {0}_decline,\n        {0}_withdraw_approval,\n        {0}_approve_many,\n        {0}_decline_many,\n",
                n.plural
            )
        } else {
            String::new()
        },
        // A person field's people (RFC 0096), over the backend; an approval
        // asks one of them (RFC 0097).
        people_command =
            if backend.is_some() && (m.approval || m.editable.iter().any(Field::is_person)) {
                format!("        {0}_people,\n        {0}_person,\n", n.plural)
            } else {
                String::new()
            },
        // A record's stage, and moving it (RFC 0107).
        stage_command = if backend.is_some() && m.editable.iter().any(Field::is_stage) {
            let board = if m.board {
                format!("        {0}_board,\n        {0}_stage_times,\n", n.plural)
            } else {
                String::new()
            };
            format!("        {0}_stage,\n        {0}_move,\n{board}", n.plural)
        } else {
            String::new()
        },
        // A team field's teams, and taking a record from one (RFC 0102).
        teams_command = if backend.is_some() && m.editable.iter().any(Field::is_team) {
            let take = if m.editable.iter().any(Field::is_person) {
                format!("        {0}_take,\n", n.plural)
            } else {
                String::new()
            };
            format!("        {0}_teams,\n        {0}_team,\n{take}", n.plural)
        } else {
            String::new()
        },
        reminders_command = if m.reminders {
            format!(
                "        {0}_reminders,\n        {0}_remind,\n        {0}_reminder_done,\n        {0}_reminder_delete,\n",
                n.plural
            )
        } else {
            String::new()
        },
        watch_command = if m.watch {
            format!("        {0}_watching,\n        {0}_watch,\n", n.plural)
        } else {
            String::new()
        },
        history_command = if m.history {
            format!(
                "        {0}_history,\n        {0}_put_back,\n        {0}_put_back_batch,\n",
                n.plural
            )
        } else {
            String::new()
        },
        restore_many_command = if m.soft_deletes {
            format!("        {}_restore_many,\n", n.plural)
        } else {
            String::new()
        },
        downloads = m
            .editable
            .iter()
            .filter(|f| f.is_file())
            .map(|f| format!("        {p}_{},\n", f.name))
            .collect::<String>(),
    )
}

/// `#[command(live, can = "..", link = "..")]`, with what's given.
pub(crate) fn command_attr(live: bool, ability: Option<String>, link: Option<String>) -> String {
    let mut parts = Vec::new();
    if live {
        parts.push("live".to_owned());
    }
    if let Some(ability) = ability {
        parts.push(format!("can = \"{ability}\""));
    }
    if let Some(link) = link {
        parts.push(format!("link = \"{link}\""));
    }
    if parts.is_empty() {
        "#[command]".into()
    } else {
        format!("#[command({})]", parts.join(", "))
    }
}

fn render_commands(m: &ModelInfo, n: &Names, abilities: bool) -> String {
    let ty = &n.ty;
    let p = &n.plural;
    let var = &n.module;
    let human = &n.human;
    let pk = &m.pk;
    // The reads are live (RFC 0002): the list and the detail view update
    // themselves when a write — in any window — changes what they read. Each
    // links to its page, for the assistant's panel (RFC 0013).
    let attr = |verb: &str, live: bool, link: Option<String>| {
        command_attr(live, abilities.then(|| format!("{p}.{verb}")), link)
    };

    let searchable: Vec<String> = m
        .editable
        .iter()
        .filter(|f| f.kind == Kind::Text)
        .map(|f| f.column.clone())
        .collect();
    // The list's filters (RFC 0069): a typed field each, so a filter from the
    // frontend on anything else is dropped by serde, and never reaches SQL.
    let filtered = filtered_fields(m);
    let (filters_use, filters_field, filters_struct, filters_apply) = match filters_parts(
        m,
        ty,
        "elyra::db::filter",
    ) {
        None => (String::new(), String::new(), String::new(), String::new()),
        Some(parts) => {
            let apply: Vec<String> = filtered
                .iter()
                .map(|(f, kind)| {
                    let how = match kind {
                        Filter::Text => "filter_text",
                        Filter::Dates => "filter_dates",
                        Filter::Range => "filter_range",
                        // A due field and a stage are over the backend only (RFC 0106, 0107).
                        Filter::Flag | Filter::Keys | Filter::Due | Filter::Stage => {
                            "filter_options"
                        }
                    };
                    format!("        .{how}(\"{}\", filters.{})", f.column, f.name)
                })
                .collect();
            let apply = format!("{};\n", apply.join("\n"));
            (
                parts.uses,
                parts.field,
                parts.strukt,
                format!("    let filters = query.filters.unwrap_or_default();\n    let rows = rows\n{apply}"),
            )
        }
    };
    let has_unique = m.editable.iter().any(|f| f.unique);
    let rules_block = if has_unique {
        let list: String = m
            .editable
            .iter()
            .map(|f| {
                let rule = rules(f, &m.table);
                if f.unique {
                    format!("        (\"{}\", format!(\"{rule}\")),\n", f.name)
                } else {
                    format!("        (\"{}\", \"{rule}\".to_string()),\n", f.name)
                }
            })
            .collect();
        format!(
            "/// The rules for [`{ty}Input`]. On update `id` is the row being saved, which\n\
             /// the `unique` rules skip.\n\
             fn rules(id: Option<i64>) -> Vec<(&'static str, String)> {{\n\
             \x20   let except = id.map(|id| format!(\",{{id}}\")).unwrap_or_default();\n\
             \x20   vec![\n{list}    ]\n}}\n"
        )
    } else {
        let list: String = m
            .editable
            .iter()
            .map(|f| format!("    (\"{}\", \"{}\"),\n", f.name, rules(f, &m.table)))
            .collect();
        format!(
            "/// The rules for [`{ty}Input`], on create and update.\n\
             const RULES: &[(&str, &str)] = &[\n{list}];\n"
        )
    };
    let validator_init = if has_unique {
        "        let rules = rules(id);\n        \
         let mut validator = Validator::new(&data);\n        \
         for (field, rule) in &rules {\n            \
         validator = validator.rule(field, rule);\n        }\n"
    } else {
        "        let mut validator = Validator::new(&data).rules(RULES);\n"
    };
    let (validate_params, validate_store, validate_update) = if has_unique {
        (", id: Option<i64>", ", None", ", Some(id)")
    } else {
        ("", "", "")
    };
    let input_fields: String = m
        .editable
        .iter()
        .map(|f| format!("    pub {}: Option<{}>,\n", f.name, f.ty))
        .collect();
    let apply: String = m
        .editable
        .iter()
        .map(|f| {
            if f.nullable {
                format!("        {var}.{0} = self.{0};\n", f.name)
            } else {
                format!("        if let Some({0}) = self.{0} {{\n            {var}.{0} = {0};\n        }}\n", f.name)
            }
        })
        .collect();
    let destroy = if m.soft_deletes {
        format!(
            "    // A soft delete: the row stays, with `deleted_at` set, and `with_trashed()`\n    \
             // still reaches it.\n    \
             {ty}::query().where_eq(\"{pk}\", id).soft_delete(&db).await?;\n"
        )
    } else {
        format!("    {var}.delete(&db).await?;\n")
    };
    // `find` first either way, so a missing row is "not found", not a no-op.
    let destroy_find = if m.soft_deletes {
        "    find(&db, id).await?;\n".to_string()
    } else {
        format!("    let {var} = find(&db, id).await?;\n")
    };
    // The doc comments are also what the app's assistant and an MCP agent
    // read about each command (RFC 0011): say what the arguments do.
    let destroy_doc = if m.soft_deletes {
        format!(
            "/// Soft-delete the {human} with this `{pk}`: it's hidden from the list and\n\
             /// `show`, but kept."
        )
    } else {
        format!("/// Delete the {human} with this `{pk}`. It can't be undone.")
    };
    let index_doc = {
        let search = if searchable.is_empty() {
            "nothing yet".to_string()
        } else {
            searchable
                .iter()
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let sort = m
            .columns
            .iter()
            .map(|c| format!("`{c}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let filters = if filtered.is_empty() {
            String::new()
        } else {
            let by = filtered
                .iter()
                .map(|(f, _)| format!("`{}`", f.column))
                .collect::<Vec<_>>()
                .join(", ");
            format!("\n/// `filters` narrows it by {by} (RFC 0069).")
        };
        format!(
            "/// A page of {p}, searched and sorted. `search` matches {search};\n\
             /// `sort` is one of {sort}; `direction` is `asc` or `desc`;\n\
             /// `group`, one of the same, groups the page by it (RFC 0074);\n\
             /// `per_page` is at most {MAX_PER_PAGE}.{filters}"
        )
    };
    let required: Vec<String> = m
        .editable
        .iter()
        .filter(|f| is_required(f))
        .map(|f| format!("`{}`", f.name))
        .collect();
    let store_doc = if required.is_empty() {
        format!("/// Create a {human}.")
    } else {
        format!("/// Create a {human}. Required: {}.", required.join(", "))
    };
    let many = render_update_many(m, n, &attr("update", false, None));

    format!(
        r#"//! `{ty}` commands — generated by `rata make:resource`, and yours to change.
//!
//! Laravel's resource verbs, one command each. Validation runs on create and
//! update alike, the list sorts through an allowlist and a page is capped, so
//! the frontend can't reach past what's written here.{abilities_note}

use elyra::db::model::{{Page, Value}};
{filters_use}use elyra::{{command, Ctx, Database, Error, Result, Translator, Validator}};
use serde::{{Deserialize, Serialize}};

use {module}::{ty};

/// Rows per page when the frontend doesn't say.
const PER_PAGE: i64 = {PER_PAGE};
/// The most rows a page holds, whatever the frontend asks for.
pub(super) const MAX_PER_PAGE: i64 = {MAX_PER_PAGE};
/// Columns the list sorts by. Anything else sorts by `{pk}`: a sort column from
/// the frontend never reaches SQL unchecked.
const SORTABLE: &[&str] = &[{sortable}];
/// Columns the search box matches.
const SEARCHABLE: &[&str] = &[{searchable}];
{rules_block}
/// What the list asks for: a search term, a sort and a page.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct {ty}Query {{
    pub search: Option<String>,
    /// A column from `SORTABLE`.
    pub sort: Option<String>,
    /// `"asc"` (the default) or `"desc"`.
    pub direction: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    /// A column from `SORTABLE` to group the page by (RFC 0074).
    pub group: Option<String>,
{trashed_field}{filters_field}}}
{filters_struct}
/// What a form may set — no `{pk}` and no timestamps, so a request can't set
/// them. Every field is optional *here* so that a missing one comes back as a
/// validation message rather than a decode error; the rules say what's required.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}Input {{
{input_fields}}}

impl {ty}Input {{
    /// Check the input against the rules, in the app's language when it has an
    /// `I18nProvider`.
    async fn validate(&self, ctx: &Ctx, db: &Database{validate_params}) -> Result<()> {{
        let data = serde_json::to_value(self).map_err(Error::command)?;
        let translator = ctx.try_get::<Translator>();
{validator_init}        if let Some(translator) = translator.as_deref() {{
            validator = validator.translator(translator);
        }}
        validator.validate_with(db).await?;
        Ok(())
    }}

    /// Copy the validated fields onto `{var}`.
    fn apply(self, {var}: &mut {ty}) {{
{apply}    }}
}}

/// Dispatched after a {human} is created. React with `App::listen`, or send it
/// to every window with `App::broadcast`.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}Created {{
    pub {var}: {ty},
}}

/// Dispatched after a {human} is updated.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}Updated {{
    pub {var}: {ty},
}}

/// Dispatched after a {human} is deleted.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}Deleted {{
    pub id: i64,
}}

{index_doc}
{attr_index}
pub async fn {p}_index(ctx: Ctx, query: {ty}Query) -> Result<Page<{ty}>> {{
    let db = ctx.get::<Database>();
    let sort = query
        .sort
        .as_deref()
        .filter(|column| SORTABLE.contains(column))
        .unwrap_or("{pk}");
    let search = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let rows = {ty}::query()
        .when_some(search, |q, term| q.or_where_like(SEARCHABLE, format!("%{{term}}%")));
{trashed_apply}{filters_apply}    let rows = if query.direction.as_deref() == Some("desc") {{
        rows.order_by_desc(sort)
    }} else {{
        rows.order_by(sort)
    }};
    // A stable order within equal values, so rows don't move between pages.
    let rows = rows.when(sort != "{pk}", |q| q.order_by("{pk}"));
    let per_page = query.per_page.unwrap_or(PER_PAGE).clamp(1, MAX_PER_PAGE);
    let page = query.page.unwrap_or(1).max(1);
    // Grouped (RFC 0074): ordered by the group first, each group's count in
    // the page's `groups`. A group not in `SORTABLE` isn't one.
    let group = query
        .group
        .as_deref()
        .filter(|column| SORTABLE.contains(column));
    Ok(match group {{
        Some(column) => rows.paginate_grouped(&db, page, per_page, column).await?,
        None => rows.paginate(&db, page, per_page).await?,
    }})
}}

/// One {human}, by its `{pk}`.
{attr_show}
pub async fn {p}_show(ctx: Ctx, id: i64) -> Result<{ty}> {{
    find(&ctx.get::<Database>(), id).await
}}

{store_doc}
{can_create}
pub async fn {p}_store(ctx: Ctx, input: {ty}Input) -> Result<{ty}> {{
    let db = ctx.get::<Database>();
    input.validate(&ctx, &db{validate_store}).await?;
    let mut {var} = {ty}::default();
    input.apply(&mut {var});
    {var}.insert(&db).await?;
    ctx.dispatch({ty}Created {{
        {var}: {var}.clone(),
    }})
    .await?;
    Ok({var})
}}

/// Update the {human} with this `{pk}`, with the same rules as create: send
/// every required field.
{can_update}
pub async fn {p}_update(ctx: Ctx, id: i64, input: {ty}Input) -> Result<{ty}> {{
    let db = ctx.get::<Database>();
    let mut {var} = find(&db, id).await?;
    input.validate(&ctx, &db{validate_update}).await?;
    input.apply(&mut {var});
    {var}.update(&db).await?;
    ctx.dispatch({ty}Updated {{
        {var}: {var}.clone(),
    }})
    .await?;
    Ok({var})
}}
{many}
{destroy_doc}
{can_delete}
pub async fn {p}_destroy(ctx: Ctx, id: i64) -> Result<()> {{
    let db = ctx.get::<Database>();
{destroy_find}{destroy}    ctx.dispatch({ty}Deleted {{ id }}).await?;
    Ok(())
}}

/// What [`{p}_destroy_many`] did: how many rows it deleted, and the ones it
/// didn't, with why, by `{pk}`.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}DestroyMany {{
    pub deleted: u64,
    pub failed: std::collections::BTreeMap<i64, String>,
}}

/// Delete many {human}s at once (RFC 0087): each found first (a missing one
/// is in `failed`), then the ones there in one statement{soft_note}.
{can_delete}
pub async fn {p}_destroy_many(ctx: Ctx, ids: Vec<i64>) -> Result<{ty}DestroyMany> {{
    let db = ctx.get::<Database>();
    let mut found = Vec::new();
    let mut failed = std::collections::BTreeMap::new();
    for id in ids {{
        if {ty}::find(&db, id).await?.is_some() {{
            found.push(id);
        }} else {{
            failed.insert(id, format!("{human} {{id}} not found"));
        }}
    }}
    let deleted = if found.is_empty() {{
        0
    }} else {{
        {ty}::query()
            .where_in("{pk}", found.clone())
            .{delete_call}(&db)
            .await?
    }};
    for id in found {{
        ctx.dispatch({ty}Deleted {{ id }}).await?;
    }}
    Ok({ty}DestroyMany {{ deleted, failed }})
}}
{restore_many}{history}{comments}{reminders}
async fn find(db: &Database, id: i64) -> Result<{ty}> {{
    {ty}::find(db, id)
        .await?
        .ok_or_else(|| Error::command(format!("{human} {{id}} not found")))
}}
"#,
        module = m.module,
        abilities_note = if abilities {
            "\n//!\n//! Every command needs an ability from `ABILITIES`, which the app must grant."
        } else {
            ""
        },
        sortable = quoted_list(&m.columns),
        searchable = quoted_list(&searchable),
        attr_index = attr("view", true, Some(format!("/{p}"))),
        attr_show = attr("view", true, Some(format!("/{p}/{{id}}"))),
        can_create = attr("create", false, Some(format!("/{p}/{{result.{pk}}}"))),
        can_update = attr("update", false, Some(format!("/{p}/{{id}}"))),
        can_delete = attr("delete", false, None),
        trashed_field = if m.soft_deletes {
            "    /// The trash (RFC 0088): `\"with\"` the deleted rows too, `\"only\"` them.\n    pub trashed: Option<String>,\n"
        } else {
            ""
        },
        trashed_apply = if m.soft_deletes {
            "    // The trash (RFC 0088): the deleted with the rest, or alone.\n    \
             let rows = match query.trashed.as_deref() {\n        \
             Some(\"only\") => rows.only_trashed(),\n        \
             Some(\"with\") => rows.with_trashed(),\n        \
             _ => rows,\n    };\n"
        } else {
            ""
        },
        comments = if m.comments {
            format!(
                r#"
/// The {human}'s comments (RFC 0092), newest first, 25 at a time; `before`
/// is the last one's `id` for the next page.
{can_live}
pub async fn {p}_comments(ctx: Ctx, id: i64, before: Option<i64>) -> Result<Vec<elyra::db::comments::Comment>> {{
    let db = ctx.get::<Database>();
    Ok(elyra::db::comments::list(&db, <{ty} as elyra::Model>::TABLE, &id.to_string(), before, 25).await?)
}}

/// Comment on the {human} (RFC 0092): plain text, `@[name](id)` for a
/// mention, by the command's user.
{can}
pub async fn {p}_comment(ctx: Ctx, id: i64, body: String) -> Result<elyra::db::comments::Comment> {{
    let db = ctx.get::<Database>();
    let record = find(&db, id).await?;
    let title = elyra::db::comments::title_of(&record);
    Ok(elyra::db::comments::post(&db, <{ty} as elyra::Model>::TABLE, &id.to_string(), title.as_deref(), &body).await?)
}}

/// Change a comment on the {human}: its author's, or with `comments.moderate`.
{can}
pub async fn {p}_comment_edit(ctx: Ctx, id: i64, comment: i64, body: String) -> Result<elyra::db::comments::Comment> {{
    let db = ctx.get::<Database>();
    let comment = {p}_comment_of(&db, id, comment).await?;
    let moderate = elyra::security::may(&ctx, "comments.moderate");
    Ok(elyra::db::comments::edit(&db, comment.id, &body, moderate).await?)
}}

/// Delete a comment on the {human}: its author's, or with `comments.moderate`.
{can}
pub async fn {p}_comment_delete(ctx: Ctx, id: i64, comment: i64) -> Result<()> {{
    let db = ctx.get::<Database>();
    let comment = {p}_comment_of(&db, id, comment).await?;
    let moderate = elyra::security::may(&ctx, "comments.moderate");
    Ok(elyra::db::comments::delete(&db, comment.id, moderate).await?)
}}

/// The {human} `id`'s comment `comment`, or an error.
async fn {p}_comment_of(db: &Database, id: i64, comment: i64) -> Result<elyra::db::comments::Comment> {{
    match elyra::db::comments::find(db, comment).await? {{
        Some(c) if c.model == <{ty} as elyra::Model>::TABLE && c.record == id.to_string() => Ok(c),
        _ => Err(Error::command(format!("{human} {{id}} has no comment {{comment}}"))),
    }}
}}
"#,
                can_live = attr("view", true, None),
                can = attr("view", false, None),
            )
        } else {
            String::new()
        },
        reminders = if m.reminders {
            format!(
                r#"
/// The user's open reminders on the {human} (RFC 0095), soonest first.
{can_live}
pub async fn {p}_reminders(ctx: Ctx, id: i64) -> Result<Vec<elyra::db::reminders::Reminder>> {{
    let db = ctx.get::<Database>();
    Ok(elyra::db::reminders::of_record(&db, <{ty} as elyra::Model>::TABLE, &id.to_string()).await?)
}}

/// Remind the user of the {human} at `at` (unix seconds), with `note` (RFC 0095).
{can}
pub async fn {p}_remind(ctx: Ctx, id: i64, at: i64, note: String) -> Result<elyra::db::reminders::Reminder> {{
    let db = ctx.get::<Database>();
    let record = find(&db, id).await?;
    let title = elyra::db::reminders::title_of(&record);
    Ok(elyra::db::reminders::set(&db, <{ty} as elyra::Model>::TABLE, &id.to_string(), title.as_deref(), at, &note).await?)
}}

/// Mark the user's reminder `reminder` on the {human} done.
{can}
pub async fn {p}_reminder_done(ctx: Ctx, id: i64, reminder: i64) -> Result<elyra::db::reminders::Reminder> {{
    let db = ctx.get::<Database>();
    {p}_reminder_of(&db, id, reminder).await?;
    Ok(elyra::db::reminders::done(&db, reminder).await?)
}}

/// Delete the user's reminder `reminder` on the {human}.
{can}
pub async fn {p}_reminder_delete(ctx: Ctx, id: i64, reminder: i64) -> Result<()> {{
    let db = ctx.get::<Database>();
    {p}_reminder_of(&db, id, reminder).await?;
    Ok(elyra::db::reminders::delete(&db, reminder).await?)
}}

/// The {human} `id`'s open reminder `reminder`, the user's own, or an error.
async fn {p}_reminder_of(db: &Database, id: i64, reminder: i64) -> Result<elyra::db::reminders::Reminder> {{
    elyra::db::reminders::of_record(db, <{ty} as elyra::Model>::TABLE, &id.to_string())
        .await?
        .into_iter()
        .find(|r| r.id == reminder)
        .ok_or_else(|| Error::command(format!("{human} {{id}} has no reminder {{reminder}}")))
}}
"#,
                can_live = attr("view", true, None),
                can = attr("view", false, None),
            )
        } else {
            String::new()
        },
        history = if m.history {
            format!(
                r#"
/// The {human}'s history (RFC 0089): who changed what, and when, newest
/// first, 25 at a time; `before` is the last line's `id` for the next page.
{can}
pub async fn {p}_history(ctx: Ctx, id: i64, before: Option<i64>) -> Result<Vec<elyra::db::history::Line>> {{
    let db = ctx.get::<Database>();
    Ok(elyra::db::history::lines(&db, <{ty} as elyra::Model>::TABLE, &id.to_string(), before, 25).await?)
}}

/// Put a change from the {human}'s history back (RFC 0091): the line's
/// fields (only `fields`, when given) to their values from before it. A
/// field someone changed since is left as it is, in `skipped` with who.
{update}
pub async fn {p}_put_back(ctx: Ctx, id: i64, line: i64, fields: Vec<String>) -> Result<elyra::db::history::PutBack> {{
    let db = ctx.get::<Database>();
    let done = {ty}::query().put_back(&db, id, line, &fields).await?;
    if !done.put_back.is_empty() {{
        if let Some({var}) = {ty}::find(&db, id).await? {{
            ctx.dispatch({ty}Updated {{ {var} }}).await?;
        }}
    }}
    Ok(done)
}}

/// Put a batch from the history back (RFC 0091): each of its {human}
/// rows to its own value from before, under one new batch; the ones that
/// couldn't be are in `failed`, with why.
{update}
pub async fn {p}_put_back_batch(ctx: Ctx, batch: String) -> Result<elyra::db::history::PutBackMany> {{
    let db = ctx.get::<Database>();
    let done = {ty}::query().put_back_batch(&db, &batch).await?;
    // Each row put back, as its update tells it.
    for line in elyra::db::history::batch(&db, &batch, None, 10_000).await? {{
        if line.model != <{ty} as elyra::Model>::TABLE || done.failed.contains_key(&line.record) {{
            continue;
        }}
        if let Ok(id) = line.record.parse::<i64>() {{
            if let Some({var}) = {ty}::find(&db, id).await? {{
                ctx.dispatch({ty}Updated {{ {var} }}).await?;
            }}
        }}
    }}
    Ok(done)
}}
"#,
                can = attr("view", true, None),
                update = attr("update", false, None)
            )
        } else {
            String::new()
        },
        restore_many = if m.soft_deletes {
            render_restore_many(m, n, &attr("update", false, None))
        } else {
            String::new()
        },
        soft_note = if m.soft_deletes {
            ", softly: `with_trashed()` still reaches them"
        } else {
            ""
        },
        delete_call = if m.soft_deletes {
            "soft_delete"
        } else {
            "delete"
        },
    )
}

/// `{p}_restore_many` (RFC 0088), for a model with `soft_deletes`: the
/// deleted among the ids restored in one statement.
fn render_restore_many(m: &ModelInfo, n: &Names, can_update: &str) -> String {
    let ty = &n.ty;
    let p = &n.plural;
    let var = &n.module;
    let human = &n.human;
    let pk = &m.pk;
    format!(
        r#"
/// What [`{p}_restore_many`] did: how many rows it restored, and the ones it
/// didn't, with why, by `{pk}`.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}RestoreMany {{
    pub restored: u64,
    pub failed: std::collections::BTreeMap<i64, String>,
}}

/// Restore many deleted {human}s (RFC 0088): the ones in the trash among
/// `ids`, in one statement; one that isn't deleted is in `failed`.
{can_update}
pub async fn {p}_restore_many(ctx: Ctx, ids: Vec<i64>) -> Result<{ty}RestoreMany> {{
    let db = ctx.get::<Database>();
    let mut found = Vec::new();
    let mut failed = std::collections::BTreeMap::new();
    for id in ids {{
        let trashed = {ty}::query()
            .only_trashed()
            .where_eq("{pk}", id)
            .first(&db)
            .await?;
        if trashed.is_some() {{
            found.push(id);
        }} else {{
            failed.insert(id, format!("{human} {{id}} isn't deleted"));
        }}
    }}
    let restored = if found.is_empty() {{
        0
    }} else {{
        {ty}::query()
            .only_trashed()
            .where_in("{pk}", found.clone())
            .restore(&db)
            .await?
    }};
    for id in found {{
        if let Some({var}) = {ty}::find(&db, id).await? {{
            ctx.dispatch({ty}Updated {{ {var} }}).await?;
        }}
    }}
    Ok({ty}RestoreMany {{ restored, failed }})
}}
"#
    )
}

/// Whether a field's type is `Copy`: a number or a flag, not text.
fn is_copy(f: &Field) -> bool {
    matches!(
        f.ty.as_str(),
        "i64" | "i32" | "i16" | "f64" | "f32" | "bool"
    )
}

/// Whether a field is set by a patch (RFC 0084): a plain value a column
/// holds, which an `UPDATE` sets as it is.
pub(crate) fn patchable(f: &Field) -> bool {
    // A stage moves one record at a time, by its rules (RFC 0107).
    !f.is_file()
        && !f.is_stage()
        && f.kind != Kind::Other
        && matches!(
            f.ty.as_str(),
            "String" | "i64" | "i32" | "i16" | "f64" | "f32" | "bool"
        )
}

/// The types a patch is sent in (RFC 0084), the same over a database and
/// over a backend: `{Model}Patch`, its `given` helper, `{Model}UpdateMany`.
pub(crate) fn patch_types(m: &ModelInfo, n: &Names) -> String {
    let ty = &n.ty;
    let p = &n.plural;
    let pk = &m.pk;
    let patch_fields: String = m
        .editable
        .iter()
        .filter(|f| patchable(f))
        .map(|f| {
            if f.nullable {
                format!(
                    "    #[serde(default, deserialize_with = \"given\")]\n    #[specta(type = Option<{1}>, optional)]\n    pub {0}: Option<Option<{1}>>,\n",
                    f.name, f.ty
                )
            } else {
                format!(
                    "    #[serde(default)]\n    pub {}: Option<{}>,\n",
                    f.name, f.ty
                )
            }
        })
        .collect();
    // Only an optional field needs `null` told from missing.
    let given = if m.editable.iter().any(|f| patchable(f) && f.nullable) {
        "\n/// A field given, `null` included: `Some(None)`, where a missing one is `None`.\n\
         fn given<'de, D, T>(d: D) -> std::result::Result<Option<T>, D::Error>\n\
         where\n    D: serde::Deserializer<'de>,\n    T: Deserialize<'de>,\n{\n    \
         T::deserialize(d).map(Some)\n}\n"
    } else {
        ""
    };
    format!(
        r#"
/// The fields [`{p}_update_many`] sets (RFC 0084): only the ones given. An
/// optional field given as `null` is emptied.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}Patch {{
{patch_fields}}}

{given}
/// What [`{p}_update_many`] did: how many rows it set, and the ones it didn't,
/// with their first message, by `{pk}`.
#[derive(Debug, Default, Clone, Serialize, Deserialize, specta::Type)]
pub struct {ty}UpdateMany {{
    pub updated: u64,
    pub failed: std::collections::BTreeMap<i64, String>,
}}
"#
    )
}

/// `{p}_update_many` (RFC 0084): the same fields set for many rows, each
/// validated as its update would be, the ones that pass in one statement.
fn render_update_many(m: &ModelInfo, n: &Names, can_update: &str) -> String {
    let ty = &n.ty;
    let p = &n.plural;
    let var = &n.module;
    let human = &n.human;
    let pk = &m.pk;
    let types = patch_types(m, n);
    let over: String = m
        .editable
        .iter()
        .map(|f| {
            // A number or a flag is `Copy`: taken as it is, not cloned.
            let (current, fallback) = if is_copy(f) {
                (
                    format!("{var}.{}", f.name),
                    format!("unwrap_or({var}.{})", f.name),
                )
            } else {
                (
                    format!("{var}.{}.clone()", f.name),
                    format!("unwrap_or_else(|| {var}.{}.clone())", f.name),
                )
            };
            let value = match (patchable(f), f.nullable) {
                (true, true) => format!("this.{}.{fallback}", f.name),
                (true, false) => format!("Some(this.{}.{fallback})", f.name),
                (false, true) => current,
                (false, false) => format!("Some({current})"),
            };
            format!("            {}: {value},\n", f.name)
        })
        .collect();
    let values: String = m
        .editable
        .iter()
        .filter(|f| patchable(f))
        .map(|f| {
            let value = if is_copy(f) { "*value" } else { "value.clone()" };
            format!(
                "        if let Some(value) = &self.{} {{\n            out.push((\"{}\", Value::from({value})));\n        }}\n",
                f.name, f.column
            )
        })
        .collect();
    let unique: Vec<&Field> = m
        .editable
        .iter()
        .filter(|f| f.unique && patchable(f))
        .collect();
    let unique_guard = if unique.is_empty() {
        String::new()
    } else {
        let given = unique
            .iter()
            .map(|f| format!("patch.{}.is_some()", f.name))
            .collect::<Vec<_>>()
            .join(" || ");
        let names = unique
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "    // A unique field can't be the same for more than one row.\n    \
             if ids.len() > 1 && ({given}) {{\n        \
             return Err(Error::command(\"{names} is unique: it can't be set for more than one {human} at once\"));\n    }}\n"
        )
    };
    let has_unique = m.editable.iter().any(|f| f.unique);
    let validate = if has_unique { ", Some(id)" } else { "" };
    let touch = if m.timestamps {
        "    if !values.is_empty() {\n        \
         let now = std::time::SystemTime::now()\n            \
         .duration_since(std::time::UNIX_EPOCH)\n            \
         .map(|d| d.as_secs() as i64)\n            \
         .unwrap_or(0);\n        \
         values.push((\"updated_at\", Value::from(now)));\n    }\n"
    } else {
        ""
    };
    format!(
        r#"{types}
impl {ty}Patch {{
    /// `{var}`'s input with this patch over it, to validate as its update.
    fn over(&self, {var}: &{ty}) -> {ty}Input {{
        let this = self.clone();
        {ty}Input {{
{over}        }}
    }}

    /// The columns it sets, and their values.
    fn values(&self) -> Vec<(&'static str, Value)> {{
        let mut out = Vec::new();
{values}        out
    }}
}}

/// Set the same fields of many {human}s (RFC 0084): only the fields in
/// `patch`, each row validated as its update would be, and the rows that
/// pass written in one statement. `failed` has the others.
{can_update}
pub async fn {p}_update_many(ctx: Ctx, ids: Vec<i64>, patch: {ty}Patch) -> Result<{ty}UpdateMany> {{
    let db = ctx.get::<Database>();
{unique_guard}    let mut passed = Vec::new();
    let mut failed = std::collections::BTreeMap::new();
    for id in ids {{
        let Some({var}) = {ty}::find(&db, id).await? else {{
            failed.insert(id, format!("{human} {{id}} not found"));
            continue;
        }};
        match patch.over(&{var}).validate(&ctx, &db{validate}).await {{
            Ok(()) => passed.push(id),
            Err(e) => {{
                failed.insert(id, e.to_string());
            }}
        }}
    }}
    let mut values = patch.values();
{touch}    let updated = if passed.is_empty() || values.is_empty() {{
        0
    }} else {{
        {ty}::query()
            .where_in("{pk}", passed.clone())
            .update(&db, &values)
            .await?
    }};
    for id in passed {{
        if let Some({var}) = {ty}::find(&db, id).await? {{
            ctx.dispatch({ty}Updated {{ {var} }}).await?;
        }}
    }}
    Ok({ty}UpdateMany {{ updated, failed }})
}}
"#
    )
}

fn sample(field: &Field) -> String {
    match (field.kind, field.format) {
        (_, Format::Email) => format!("Some(format!(\"{}{{n}}@example.com\"))", field.name),
        (_, Format::Date) => "Some(format!(\"2026-01-{n:02}\"))".into(),
        (_, Format::File) => "None".into(),
        // The parent row `app()` creates.
        (_, Format::Reference) => "Some(1)".into(),
        (Kind::Text, _) => format!("Some(format!(\"{} {{n}}\"))", field.name),
        (Kind::Int, _) => format!("Some(n as {})", field.ty),
        (Kind::Float, _) => format!("Some(n as {} + 0.5)", field.ty),
        (Kind::Bool, _) => "Some(true)".into(),
        (Kind::Other, _) => "Some(Default::default())".into(),
    }
}

fn column_def(field: &Field) -> String {
    let method = match field.kind {
        Kind::Text => "string",
        Kind::Int => "big_integer",
        Kind::Float => "float",
        Kind::Bool => "boolean",
        Kind::Other => "text",
    };
    let nullable = if field.nullable { ".nullable()" } else { "" };
    format!("        t.{method}(\"{}\"){nullable};\n", field.column)
}

/// A `Schema::create` for a model read from source — what the tests use when
/// no generated migration makes its table.
fn mirror_schema(m: &ModelInfo, fn_name: &str) -> String {
    let mut schema = if m.pk == "id" {
        "        t.id();\n".to_string()
    } else {
        format!("        t.id_named(\"{}\");\n", m.pk)
    };
    for f in &m.editable {
        schema.push_str(&column_def(f));
    }
    if m.timestamps {
        schema.push_str("        t.timestamps();\n");
    }
    if m.soft_deletes {
        schema.push_str("        t.soft_deletes();\n");
    }
    format!(
        "/// The `{table}` table as the model sees it. Keep it in step with your\n\
         /// migration.\n\
         fn {fn_name}() -> Schema {{\n    \
         Schema::create(\"{table}\", |t| {{\n{schema}    }})\n}}\n\n",
        table = m.table
    )
}

fn render_tests(m: &ModelInfo, n: &Names, abilities: bool) -> String {
    let ty = &n.ty;
    let p = &n.plural;
    let pk = &m.pk;
    let table = &m.table;

    // Parents of `references:` fields: a row to point at, and — unless a
    // generated migration makes it — their table.
    let mut parents: Vec<&Reference> = Vec::new();
    for r in m.editable.iter().filter_map(|f| f.references.as_ref()) {
        if !parents.iter().any(|p| p.model == r.model) {
            parents.push(r);
        }
    }
    let mut schemas = String::new();
    let mut setup = String::new();
    for r in &parents {
        if let Some(mirror) = &r.mirror {
            let f = format!("{}_schema", snake(&r.model));
            schemas.push_str(&mirror_schema(mirror, &f));
            setup.push_str(&format!(
                "    {f}().execute(&db).await.expect(\"the {} table\");\n",
                r.table
            ));
        }
    }
    if m.generated {
        setup.push_str(
            "    // Every resource's migrations — this one's included.\n    \
             db.migrator(\"migrations\")\n        \
             .run_rust(&crate::resources::migrations(), db.driver())\n        \
             .await\n        \
             .expect(\"the migrations\");\n",
        );
    } else {
        schemas.push_str(&mirror_schema(m, "schema"));
        setup.push_str("    schema().execute(&db).await.expect(\"the schema\");\n");
    }
    for r in &parents {
        let var = snake(&r.model);
        setup.push_str(&format!(
            "    // The {} every input points at.\n    \
             let mut {var} = {}::default();\n    \
             {var}.insert(&db).await.expect(\"a {}\");\n",
            var.replace('_', " "),
            r.model,
            var.replace('_', " ")
        ));
    }
    let mut imports = String::new();
    if !schemas.is_empty() {
        imports.push_str("use elyra::db::schema::Schema;\n");
    }
    let mut model_uses = format!("use {}::{ty};\n", m.module);
    for r in &parents {
        model_uses.push_str(&format!("use {}::{};\n", r.module, r.model));
    }
    let sample_fields: String = m
        .editable
        .iter()
        .map(|f| format!("        {}: {},\n", f.name, sample(f)))
        .collect();
    let required: Vec<String> = m
        .editable
        .iter()
        .filter(|f| is_required(f))
        .map(|f| f.name.clone())
        .collect();

    // The first text field doubles as a readable probe for update and search.
    let text = m.editable.iter().find(|f| f.kind == Kind::Text);
    let updated_check = match text {
        Some(f) if f.nullable => format!("    assert_eq!(updated.{0}, input(3).{0});\n", f.name),
        Some(f) => format!("    assert_eq!(Some(updated.{0}), input(3).{0});\n", f.name),
        None => String::new(),
    };
    let live_update_check = match text {
        Some(f) if f.nullable => {
            format!("    assert_eq!(shown.value().{0}, input(2).{0});\n", f.name)
        }
        Some(f) => format!(
            "    assert_eq!(Some(shown.value().{0}.clone()), input(2).{0});\n",
            f.name
        ),
        None => String::new(),
    };
    let search_block = match text {
        Some(f) => format!(
            r#"
    // Search matches any searchable column.
    let hits: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                search: input(2).{name},
                ..Default::default()
            }},),
        )
        .await;
    assert_eq!(hits.total, 1);
"#,
            name = f.name
        ),
        None => String::new(),
    };
    // A filter narrows by its column (RFC 0069): the first text one.
    // With one filterable field, `..Default::default()` would set nothing
    // (and clippy says so).
    let rest_of_filters = if m.editable.iter().filter(|f| f.filter().is_some()).count() > 1 {
        "\n                    ..Default::default()"
    } else {
        ""
    };
    let filter_block = match m.editable.iter().find(|f| f.filter() == Some(Filter::Text)) {
        Some(f) => format!(
            r#"
    // A filter narrows the list by its column (RFC 0069).
    let filtered: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                filters: Some({ty}Filters {{
                    {name}: input(2).{name},{rest_of_filters}
                }}),
                ..Default::default()
            }},),
        )
        .await;
    assert_eq!(filtered.total, 1);
"#,
            name = f.name
        ),
        None => String::new(),
    };
    let validation_test = if required.is_empty() {
        String::new()
    } else {
        format!(
            r#"
#[tokio::test]
async fn invalid_input_comes_back_field_by_field() {{
    let app = app().await;
    let bag = app
        .invoke_validation_errors("{p}_store", ({ty}Input::default(),))
        .await
        .expect("a validation bag");
    let required = [{required}];
    assert!(required.iter().all(|f| bag.contains_key(*f)), "{{bag:?}}");
    let page: Page<{ty}> = app.invoke_ok("{p}_index", ({ty}Query::default(),)).await;
    assert_eq!(page.total, 0, "nothing was written");

    // Update runs the same rules.
    let created: {ty} = app.invoke_ok("{p}_store", (input(1),)).await;
    let bag = app
        .invoke_validation_errors("{p}_update", (created.{pk}, {ty}Input::default()))
        .await
        .expect("a validation bag");
    assert!(required.iter().all(|f| bag.contains_key(*f)), "{{bag:?}}");
}}
"#,
            required = quoted_list(&required),
        )
    };
    let unique: Vec<String> = m
        .editable
        .iter()
        .filter(|f| f.unique)
        .map(|f| f.name.clone())
        .collect();
    let unique_test = if unique.is_empty() {
        String::new()
    } else {
        format!(
            r#"
#[tokio::test]
async fn unique_fields_skip_the_row_being_saved() {{
    let app = app().await;
    let first: {ty} = app.invoke_ok("{p}_store", (input(1),)).await;
    let bag = app
        .invoke_validation_errors("{p}_store", (input(1),))
        .await
        .expect("a validation bag");
    let unique = [{list}];
    assert!(unique.iter().all(|f| bag.contains_key(*f)), "{{bag:?}}");
    // Saving a row with its own values isn't a collision.
    app.invoke_ok::<{ty}>("{p}_update", (first.{pk}, input(1))).await;
}}
"#,
            list = quoted_list(&unique),
        )
    };
    let references: Vec<&Field> = m
        .editable
        .iter()
        .filter(|f| f.references.is_some())
        .collect();
    let references_test = if references.is_empty() {
        String::new()
    } else {
        let sets: String = references
            .iter()
            .map(|f| format!("    input.{} = Some(999_999);\n", f.name))
            .collect();
        let names: Vec<String> = references.iter().map(|f| f.name.clone()).collect();
        format!(
            r#"
#[tokio::test]
async fn references_must_exist() {{
    let app = app().await;
    let mut input = input(1);
{sets}    let bag = app
        .invoke_validation_errors("{p}_store", (input,))
        .await
        .expect("a validation bag");
    let references = [{list}];
    assert!(references.iter().all(|f| bag.contains_key(*f)), "{{bag:?}}");
}}
"#,
            list = quoted_list(&names),
        )
    };
    let abilities_test = if abilities {
        r#"
#[tokio::test]
async fn every_command_needs_one_of_its_abilities() {
    for command in commands() {
        let ability = command
            .ability()
            .unwrap_or_else(|| panic!("`{}` has no `can`", command.name()));
        assert!(ABILITIES.contains(&ability), "{ability}");
    }
    let app = app().await;
    assert!(ABILITIES.iter().all(|a| app.policy().grants_ability(a)));
    // Denied by default: an app that doesn't grant them can't call them.
    assert!(!TestApp::new(App::new()).policy().grants_ability(ABILITIES[0]));
}
"#
        .to_string()
    } else {
        String::new()
    };

    format!(
        r#"//! `{ty}` end to end through `TestApp` — generated by `rata make:resource`.
//! Each test gets its own throwaway SQLite file.

use elyra::db::model::Page;
{imports}use elyra::testing::TestApp;
use elyra::{{App, Database, Dispatcher}};

use super::*;
{model_uses}
{schemas}async fn app() -> TestApp {{
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("{p}-test-{{}}-{{n}}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let db = Database::connect(&elyra::db::sqlite_url(&path))
        .await
        .expect("a SQLite file");
{setup}    TestApp::new(
        App::new()
            .bind(db)
            .swap(Dispatcher::fake())
            .commands(commands())
            .allow_abilities(ABILITIES.iter().copied()),
    )
}}

/// A valid input; `n` makes each one distinct.
fn input(n: u32) -> {ty}Input {{
    {ty}Input {{
{sample_fields}    }}
}}

#[tokio::test]
async fn create_list_show_update_delete() {{
    let app = app().await;
    let created: {ty} = app.invoke_ok("{p}_store", (input(1),)).await;
    assert!(created.{pk} > 0);
    app.invoke_ok::<{ty}>("{p}_store", (input(2),)).await;

    let page: Page<{ty}> = app.invoke_ok("{p}_index", ({ty}Query::default(),)).await;
    assert_eq!(page.total, 2);

    let shown: {ty} = app.invoke_ok("{p}_show", (created.{pk},)).await;
    assert_eq!(shown.{pk}, created.{pk});

    let updated: {ty} = app.invoke_ok("{p}_update", (created.{pk}, input(3))).await;
{updated_check}
    app.invoke_ok::<()>("{p}_destroy", (created.{pk},)).await;
    let gone = app.invoke_err("{p}_show", (created.{pk},)).await;
    assert!(gone.contains("not found"), "{{gone}}");

    let events = app.get::<Dispatcher>();
    events.assert_dispatched::<{ty}Created>();
    events.assert_dispatched::<{ty}Updated>();
    events.assert_dispatched_with(|e: &{ty}Deleted| e.id == created.{pk});
}}

#[tokio::test]
async fn search_sort_and_paging() {{
    let app = app().await;
    for n in 1..=3 {{
        app.invoke_ok::<{ty}>("{p}_store", (input(n),)).await;
    }}
{search_block}{filter_block}
    let newest_first: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                direction: Some("desc".into()),
                ..Default::default()
            }},),
        )
        .await;
    assert!(newest_first.data[0].{pk} > newest_first.data[1].{pk});

    // A column outside the allowlist is ignored, not interpolated.
    let unknown: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                sort: Some("{pk}; DROP TABLE {table}".into()),
                ..Default::default()
            }},),
        )
        .await;
    assert_eq!(unknown.total, 3);

    let second: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                page: Some(2),
                per_page: Some(2),
                ..Default::default()
            }},),
        )
        .await;
    assert_eq!((second.data.len(), second.last_page), (1, 2));

    let capped: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                per_page: Some(1_000_000),
                ..Default::default()
            }},),
        )
        .await;
    assert_eq!(capped.per_page, MAX_PER_PAGE);

    // Grouped (RFC 0074): each group on the page with its count; a column
    // that isn't sortable isn't a group.
    let grouped: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                group: Some("{pk}".into()),
                per_page: Some(2),
                ..Default::default()
            }},),
        )
        .await;
    let groups = grouped.groups.expect("a grouped page has its groups");
    assert_eq!(groups.len(), 2);
    assert!(groups.values().all(|g| g.count == 1));
    let unknown: Page<{ty}> = app
        .invoke_ok(
            "{p}_index",
            ({ty}Query {{
                group: Some("{pk}; DROP TABLE {table}".into()),
                ..Default::default()
            }},),
        )
        .await;
    assert!(unknown.groups.is_none());
}}

#[tokio::test]
async fn the_list_and_the_record_are_live() {{
    let app = app().await;
    let mut list = app
        .live::<Page<{ty}>>("{p}_index", ({ty}Query::default(),))
        .await;
    assert_eq!(list.value().total, 0);

    // A write — from any window — reaches the list without a reload.
    let created: {ty} = app.invoke_ok("{p}_store", (input(1),)).await;
    assert_eq!(list.next().await.total, 1);

    let mut shown = app.live::<{ty}>("{p}_show", (created.{pk},)).await;
    app.invoke_ok::<{ty}>("{p}_update", (created.{pk}, input(2)))
        .await;
    shown.next().await;
{live_update_check}
    // Deleted: the list drops it, and the detail view hears it's gone.
    app.invoke_ok::<()>("{p}_destroy", (created.{pk},)).await;
    while list.value().total != 0 {{
        list.next().await;
    }}
    let gone = shown.next_update().await.unwrap_err();
    assert!(gone.contains("not found"), "{{gone}}");
}}
{validation_test}{unique_test}{references_test}{abilities_test}"#
    )
}

// ---------------------------------------------------------------------------
// The command
// ---------------------------------------------------------------------------

/// The files the resource consists of, rendered.
fn render(m: &ModelInfo, abilities: bool, backend: Option<&str>) -> Vec<(String, String)> {
    let n = names(&m.name);
    match backend {
        Some(path) => vec![
            ("mod.rs".into(), render_mod(m, &n, abilities, Some(path))),
            (
                "commands.rs".into(),
                crate::resource_backend::render_commands(m, &n, abilities, path),
            ),
            (
                "tests.rs".into(),
                crate::resource_backend::render_tests(m, &n, abilities),
            ),
            (
                "model.rs".into(),
                crate::resource_backend::render_model(m, &n, path),
            ),
        ],
        None => vec![
            ("mod.rs".into(), render_mod(m, &n, abilities, None)),
            ("commands.rs".into(), render_commands(m, &n, abilities)),
            ("tests.rs".into(), render_tests(m, &n, abilities)),
        ],
    }
}

/// Format the generated files the way `cargo fmt` would. Without a `rustfmt`
/// they're left as rendered — valid, just not as tidy.
pub(crate) fn format(paths: &[PathBuf]) {
    let status = std::process::Command::new("rustfmt")
        .args(["--edition", "2021"])
        .args(paths)
        .status();
    if let Ok(status) = status {
        if !status.success() {
            eprintln!("warning: rustfmt couldn't format the generated files ({status})");
        }
    }
}

/// `rata make:resource <Model> [--force] [--dry-run] [--no-abilities]`
pub fn make_resource(cfg: &Config) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    run(cfg, &args)
}

fn run(cfg: &Config, args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let src = cfg.root.join("src");
    let model = if opts.generate {
        // Decision 1 of the RFC: never a second `Customer` next to yours.
        let own = src.join("resources").join(snake(&opts.model));
        if let Some(existing) = model_file(&src, &opts.model) {
            if !existing.starts_with(&own) {
                return Err(format!(
                    "`{}` is already a model ({}) — drop `--generate` to build the resource on it",
                    opts.model,
                    existing.display()
                ));
            }
            if !opts.force {
                return Err(format!(
                    "`{}` was generated before ({}) — pass --force to regenerate it",
                    opts.model,
                    existing.display()
                ));
            }
        }
        generate::model_from_fields(&opts.model, &opts.fields, &src)?
    } else {
        let model = find_model(&src, &opts.model)?;
        refuse_generated(&src, &model)?;
        model
    };
    // `--history` (RFC 0089): a generated model gets the attribute; one of
    // yours is told to add it, and the resource is built as if it had it.
    let model = if opts.history && !model.history {
        if !opts.generate {
            println!(
                "Add `history` to `{}`'s #[model(...)] so its writes are kept (RFC 0089).",
                model.name
            );
        }
        ModelInfo {
            history: true,
            ..model
        }
    } else {
        model
    };
    // `--comments` (RFC 0092), the same way.
    let model = if opts.comments && !model.comments {
        if !opts.generate {
            println!(
                "Add `comments` to `{}`'s #[model(...)] so its records have comments (RFC 0092).",
                model.name
            );
        }
        ModelInfo {
            comments: true,
            ..model
        }
    } else {
        model
    };
    // `--remind` (RFC 0095), the same way.
    let model = if opts.remind && !model.reminders {
        if !opts.generate {
            println!(
                "Add `reminders` to `{}`'s #[model(...)] so a user can set reminders on its records (RFC 0095).",
                model.name
            );
        }
        ModelInfo {
            reminders: true,
            ..model
        }
    } else {
        model
    };
    // `--watch` (RFC 0094): Laravel's, nothing on the Rust model.
    let model = ModelInfo {
        watch: opts.watch,
        approval: opts.approval,
        board: opts.board,
        ..model
    };

    let manifest = std::fs::read_to_string(cfg.root.join("Cargo.toml"))
        .map_err(|e| format!("Cargo.toml: {e}"))?;
    let files = model.editable.iter().any(Field::is_file);
    if model.editable.iter().any(Field::is_person) && opts.backend.is_none() {
        return Err(
            "a `user` field is a person on the Laravel backend (RFC 0096): use it with `--backend /api/<plural>`"
                .into(),
        );
    }
    if model.editable.iter().any(|f| f.due) && opts.backend.is_none() {
        return Err(
            "a `due` field is a deadline on the Laravel backend (RFC 0106): use it with `--backend /api/<plural>`"
                .into(),
        );
    }
    if model.editable.iter().any(Field::is_stage) && opts.backend.is_none() {
        return Err(
            "a `stage(...)` field is a record's stage on the Laravel backend (RFC 0107): use it with `--backend /api/<plural>`"
                .into(),
        );
    }
    if model.board && !model.editable.iter().any(Field::is_stage) {
        return Err(
            "--board is a list by its stages (RFC 0108): it needs a `stage(...)` field, e.g. `status:stage(new,open,solved)`"
                .into(),
        );
    }
    if model.editable.iter().any(Field::is_team) && opts.backend.is_none() {
        return Err(
            "a `team` field is a team on the Laravel backend (RFC 0102): use it with `--backend /api/<plural>`"
                .into(),
        );
    }
    if files && opts.backend.is_none() {
        return Err(
            "a `file` field is a file on the Laravel backend: use it with `--backend /api/<plural>`"
                .into(),
        );
    }
    let missing = missing_dependencies(&manifest, opts.backend.is_some(), files);
    if !missing.is_empty() {
        return Err(format!(
            "Cargo.toml needs, before the resource can build (rata doesn't edit it):\n  {}",
            missing.join("\n  ")
        ));
    }

    // The views are built from @elyra/ui (RFC 0012): an app scaffolded before
    // 0.21 adds it first (rata doesn't edit package.json).
    if opts.view {
        let package = cfg.root.join(&cfg.frontend_dir).join("package.json");
        let text = std::fs::read_to_string(&package).unwrap_or_default();
        if !has_elyra_ui(&text) {
            return Err(format!(
                "the views use @elyra/ui, which {} doesn't have (rata doesn't edit it). Add to its dependencies
  \"@elyra/ui\": \"https://github.com/kwhorne/elyra-framework/releases/download/v{v}/elyra-ui-{v}.tgz\"\nimport its tokens first in main.js
  import \"@elyra/ui/tokens.css\";\nand run `npm install`",
                package.display(),
                v = env!("CARGO_PKG_VERSION"),
            ));
        }
        if files && installed_ui_lacks(&cfg.root.join(&cfg.frontend_dir), "FileField") {
            println!(
                "note: the form's file field is @elyra/ui's FileField (0.23), which the installed @elyra/ui doesn't have.\n  Point \"@elyra/ui\" in {} at v{v} and run `npm install`.",
                package.display(),
                v = env!("CARGO_PKG_VERSION"),
            );
        }
        let dates = model
            .editable
            .iter()
            .any(|f| f.format == Format::Date && !f.is_file());
        if opts.presence && installed_ui_lacks(&cfg.root.join(&cfg.frontend_dir), "Presence") {
            println!(
                "note: --presence uses @elyra/ui's Presence (0.26), which the installed @elyra/ui doesn't have.\n  Point \"@elyra/ui\" in {} at v{v} and run `npm install`.",
                package.display(),
                v = env!("CARGO_PKG_VERSION"),
            );
        }
        if dates && installed_ui_lacks(&cfg.root.join(&cfg.frontend_dir), "DatePicker") {
            println!(
                "note: the form's date fields are @elyra/ui's DatePicker (0.25), which the installed @elyra/ui doesn't have.\n  Point \"@elyra/ui\" in {} at v{v} and run `npm install`.",
                package.display(),
                v = env!("CARGO_PKG_VERSION"),
            );
        }
    }

    let layout = Layout::new(&cfg.root, Path::new(&cfg.frontend_dir));
    let n = names(&model.name);
    let dir = layout.rust.join(&n.module);
    let mut files = render(&model, opts.abilities, opts.backend.as_deref());
    if opts.generate && opts.backend.is_none() {
        let migration = dir.join("migration.rs");
        let version = match std::fs::read_to_string(&migration)
            .ok()
            .and_then(|text| generate::existing_version(&text))
        {
            Some(version) => version,
            None => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                generate::next_version(now, &generate::resource_versions(&layout.rust)).to_string()
            }
        };
        files.push(("model.rs".into(), generate::render_model(&model, &n)));
        files.push((
            "migration.rs".into(),
            generate::render_migration(&model, &n, &version),
        ));
        files.push(("seeder.rs".into(), generate::render_seeder(&model, &n)));
    }

    // With --view, an existing Rust half is kept: the views are added to it.
    // `--generate` owns the whole folder, so it only replaces it with --force.
    let keep_rust = dir.exists() && !opts.force && !opts.generate;
    if keep_rust && !opts.view {
        return Err(format!(
            "{} already exists — pass --force to regenerate it (its {} are overwritten)",
            dir.display(),
            files
                .iter()
                .map(|(f, _)| f.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let views = if opts.view {
        Some(prepare_views(
            cfg,
            &model,
            &n,
            opts.force,
            opts.backend.as_deref(),
            opts.abilities,
            opts.presence,
            opts.inline,
        )?)
    } else {
        None
    };

    if opts.dry_run {
        println!("Would write (model {} in {}):", model.name, model.module);
        if keep_rust {
            println!("  (keeping {})", dir.display());
        } else {
            for (file, _) in &files {
                println!("  {}", dir.join(file).display());
            }
        }
        if let Some(views) = &views {
            for (file, _) in &views.files {
                println!("  {}", views.dir.join(file).display());
            }
            if let Some((path, _)) = &views.lang {
                println!("  {}  (+ \"{}\" labels)", path.display(), n.plural);
            }
        }
        println!("  and the registries");
        return Ok(());
    }

    if keep_rust {
        println!("Kept {} (it exists; --force regenerates it)", dir.display());
    } else {
        write_all(&dir, &files)?;
        format(&files.iter().map(|(f, _)| dir.join(f)).collect::<Vec<_>>());
    }
    if let Some(views) = &views {
        write_all(&views.dir, &views.files)?;
        match &views.lang {
            Some((path, Some(text))) => {
                std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
                println!("Added \"{}\" labels to {}", n.plural, path.display());
            }
            Some((path, None)) => println!(
                "Kept the \"{}\" labels already in {}",
                n.plural,
                path.display()
            ),
            None => {}
        }
    }
    for path in resource::sync(&layout)? {
        println!("Updated {}", path.display());
    }

    let p = &n.plural;
    println!(
        "\nCommands: {p}_index, {p}_show, {p}_store, {p}_update, {p}_update_many, {p}_destroy, {p}_destroy_many{}{}{}",
        if model.history {
            format!(", {p}_history")
        } else {
            String::new()
        },
        if model.comments {
            format!(", {p}_comments")
        } else {
            String::new()
        },
        if opts.abilities {
            format!(" — gated by {p}.view/create/update/delete")
        } else {
            String::new()
        }
    );
    if views.is_some() {
        println!("Pages: #/{p}, #/{p}/new, #/{p}/:id, #/{p}/:id/edit");
    }
    if let Some(path) = &opts.backend {
        let route = path.rsplit('/').next().unwrap_or(p);
        println!(
            "\nOn the Laravel side, under `auth:sanctum`: `Route::apiResource('{route}', {}Controller::class)`.\n\
             `index` answers the list with the package's `elyraList` (RFC 0071):\n\n{}\n\
             `store` / `update` validate, and a `422` reaches the form.\n\
             A column set for many rows (RFC 0084) is `PATCH /api/{route}`, answered by the package's\n\
             `elyraUpdateMany` (RFC 0086), each row's `update` policy checked:\n\
             `Route::patch('{route}', [{0}Controller::class, 'updateMany'])` before the resource, and\n\n{2}\n\
             Many rows deleted (RFC 0087) are `DELETE /api/{route}` with `{{ ids }}`, each row's `delete`\n\
             policy checked: `Route::delete('{route}', [{0}Controller::class, 'destroyMany'])` and\n\n\
             public function destroyMany(Request $request)\n{{\n    return {0}::query()->elyraDestroyMany($request);\n}}\n",
            model.name,
            elyra_list_hint(&model),
            update_many_hint(&model)
        );
        if model.history {
            // A record's history, kept by the package (RFC 0089).
            println!(
                "\nEach {human}'s history (RFC 0089): `use ElyraHistory;` on the {ty} model,\n\
                 `ElyraBackend::history()` in a service provider's `boot` (then `php artisan migrate`),\n\
                 and `Route::elyraHistory(['{route}' => {ty}::class])` inside `auth:sanctum`,\n\
                 each record checked with its `view` policy.",
                human = n.human,
                ty = model.name,
            );
        }
        if model.comments {
            // A record's comments, kept by the package (RFC 0092).
            println!(
                "\nEach {human}'s comments (RFC 0092): `use ElyraComments;` on the {ty} model,\n\
                 `ElyraBackend::comments()` in a service provider's `boot` (then `php artisan migrate`),\n\
                 and `Route::elyraComments(['{route}' => {ty}::class])` inside `auth:sanctum`;\n\
                 the record's channel `{route}.{{id}}` (routes/channels.php) carries them live.",
                human = n.human,
                ty = model.name,
            );
        }
        let people: Vec<&str> = model
            .editable
            .iter()
            .filter(|f| f.is_person())
            .map(|f| f.column.as_str())
            .collect();
        if !people.is_empty() {
            // A person field, the package's people (RFC 0096).
            println!(
                "\nA person on each {human} (RFC 0096): `Route::elyraPeople()` inside `auth:sanctum` (the\n\
                 people the `elyra.people` gate lets a user see), a nullable string column for {cols},\n\
                 the rule `exists:users,id`, and on the {ty} model, so the person is told and the\n\
                 history names them:\n\n  \
                 use ElyraAssignments;\n  \
                 protected $assignees = [{list}];",
                human = n.human,
                ty = model.name,
                cols = people.join(", "),
                list = people.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(", "),
            );
        }
        let teams: Vec<&str> = model
            .editable
            .iter()
            .filter(|f| f.is_team())
            .map(|f| f.column.as_str())
            .collect();
        if !teams.is_empty() {
            // A team field, the app's teams (RFC 0102).
            println!(
                "\nA team on each {human} (RFC 0102): `ElyraBackend::teams()` in a service provider's `boot`\n\
                 (the app's own teams: `teams(Team::class, of: ..., members: ...)`; without, the package's,\n\
                 then `php artisan migrate`), a nullable string column for {cols}, and\n\
                 `Route::elyraTeams(['{route}' => {ty}::class])` inside `auth:sanctum` (the teams, and\n\
                 *Take it*), and on the {ty} model:\n\n  \
                 use ElyraAssignments;\n  \
                 protected $teamFields = [{list}];",
                human = n.human,
                ty = model.name,
                cols = teams.join(", "),
                list = teams.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(", "),
            );
        }
        if let Some(due) = model.editable.iter().find(|f| f.due) {
            // A deadline, told to the person assigned (RFC 0106).
            println!(
                "\nA due date on each {human} (RFC 0106): a nullable date column {col}, and on the {ty} model:\n\n  \
                 use ElyraAssignments;\n  \
                 protected $dueField = '{col}';\n\n\
                 With a person field, `ElyraBackend::due(['{route}' => {ty}::class])` in a service provider's\n\
                 `boot` (then `php artisan migrate`; it schedules `elyra:due` every minute) tells them the\n\
                 morning before and once when it's overdue.

                 Escalated when it's late (RFC 0109): on the {ty} model, who is told (a user, users or a
                 team; `$why` is `due` or `approval`) and how long past due:

                   protected $escalateAfter = '1 day';

                   public function escalateTo(string $why): mixed
                   {{
                       return null; // the lead: $this->team?->lead
                   }}",
                human = n.human,
                ty = model.name,
                col = due.column,
            );
        }
        if let Some(stage) = model.editable.iter().find(|f| f.is_stage()) {
            // Where the work is, and the ways it moves on (RFC 0107).
            let last = stage.stages.len() - 1;
            let lines: String = stage
                .stages
                .iter()
                .enumerate()
                .map(|(i, key)| {
                    let rule = if i == last {
                        format!("'next' => ['{}'], 'closed' => true", stage.stages[i - 1])
                    } else {
                        format!("'next' => ['{}']", stage.stages[i + 1])
                    };
                    // Time in stage (RFC 0110): how long in one is too long,
                    // and (RFC 0111) when someone is told.
                    let stale = if i == 1 && i != last {
                        " // 'stale' => '3 days', 'escalate' => '5 days'"
                    } else {
                        ""
                    };
                    format!("          '{key}' => [{rule}],{stale}\n")
                })
                .collect();
            println!(
                "\nA stage on each {human} (RFC 0107): a nullable string column {col}, and on the {ty} model\n\
                 (each stage to the next and the last closed: edit the ways, and add `'ability'` or\n\
                 `'approved' => true` where a stage needs them):\n\n  \
                 use ElyraStages;\n  \
                 protected $stageField = '{col}';\n\n  \
                 protected function stages(): array\n  \
                 {{\n      \
                 return [\n{lines}      ];\n  \
                 }}\n\n\
                 And `Route::elyraStages(['{route}' => {ty}::class])` inside `auth:sanctum`; with\n\
                 `ElyraBackend::stages()` in a service provider's `boot` (then `php artisan migrate`), each\n\
                 move is kept: since when it's in its stage, a stage's `'stale'`, and the times (RFC 0110);\n\
                 a stage's `'escalate'` tells whoever the model's `escalateTo('stale')` names (RFC 0111).",
                human = n.human,
                ty = model.name,
                col = stage.column,
            );
        }
        if model.reminders {
            // A user's reminders, kept and told by the package (RFC 0095).
            println!(
                "\nReminders on each {human} (RFC 0095): `use ElyraReminders;` on the {ty} model,\n\
                 `ElyraBackend::reminders()` in a service provider's `boot` (then `php artisan migrate`;\n\
                 it schedules `elyra:reminders` every minute: run the scheduler), and\n\
                 `Route::elyraReminders(['{route}' => {ty}::class])` inside `auth:sanctum`.",
                human = n.human,
                ty = model.name,
            );
        }
        if model.approval {
            // A record's approval, kept by the package (RFC 0097).
            println!(
                "\nAn approval on each {human} (RFC 0097): `use ElyraApprovals;` on the {ty} model (with\n\
                 `$approvalFields` for the fields whose change asks again), `ElyraBackend::approvals()`\n\
                 in a service provider's `boot` (then `php artisan migrate`), and, inside `auth:sanctum`,\n\
                 `Route::elyraApprovals(['{route}' => {ty}::class])` and `Route::elyraPeople()`.\n\
                 *Approve* in the OS's notices (RFC 0103), on the `App`:\n\n  \
                 .notification_actions(resources::{module}::{p}_notices(elyra::notifications::NotificationActions::new()))",
                human = n.human,
                ty = model.name,
                module = n.module,
            );
        }
        if model.watch {
            // A record's watchers, kept by the package (RFC 0094).
            println!(
                "\nWho watches each {human} (RFC 0094): `use ElyraWatchers;` on the {ty} model (with\n\
                 `ElyraHistory` for its changes, `ElyraComments` for its comments),\n\
                 `ElyraBackend::watchers()` in a service provider's `boot` (then `php artisan migrate`),\n\
                 and `Route::elyraWatchers(['{route}' => {ty}::class])` inside `auth:sanctum`;\n\
                 a watcher is told in the app's notifications.",
                human = n.human,
                ty = model.name,
            );
        }
        if views.is_some() {
            // The list's saved views, kept on the server (RFC 0076).
            println!(
                "\nThe list's saved views on the server, the user's on every machine and the\n\
                 team's shared (RFC 0076): `Route::elyraViews()` inside `auth:sanctum`,\n\
                 `ElyraBackend::views()` in a service provider's `boot`, and `.views()` on the\n\
                 app's `Backend`. Without them, they're kept on the machine."
            );
        }
        let file_fields: Vec<&Field> = model.editable.iter().filter(|f| f.is_file()).collect();
        if !file_fields.is_empty() {
            let var = &n.module;
            let ty = &model.name;
            let mut hint = format!(
                "\nA `file` field (RFC 0009) arrives as an upload beside the other fields, on\n\
                 `store` and on `update` (sent as a POST with `_method=PUT`). The record's\n\
                 field is the file's name; keep where it's stored beside it:\n\
                 \n  // {ty}Controller@store and @update\n"
            );
            for f in &file_fields {
                let name = &f.name;
                hint.push_str(&format!(
                    "  $request->validate(['{name}' => ['nullable', 'file', 'max:20480']]);\n  \
                     if ($request->hasFile('{name}')) {{\n      \
                     ${var}->{name}_path = $request->file('{name}')->store('{route}');\n      \
                     ${var}->{name} = $request->file('{name}')->getClientOriginalName();\n  }}\n",
                    route = route,
                ));
            }
            hint.push_str("\n  // routes/api.php — one download route per file\n");
            for f in &file_fields {
                let name = &f.name;
                hint.push_str(&format!(
                    "  Route::get('/{route}/{{{var}}}/{name}', fn ({ty} ${var}) =>\n      \
                     Storage::download(${var}->{name}_path, ${var}->{name}));\n",
                    route = route,
                ));
            }
            println!("{hint}");
        }
        if opts.abilities {
            let p = &n.plural;
            println!(
                "\nWhat each user may do is Laravel's (RFC 0010). With `.abilities()` on the app's\n\
                 `Backend`, the views hide what the user can't do and the commands refuse it before\n\
                 a request. With spatie/laravel-permission and elyracode/elyra-backend:\n\
                 \n  // once: the permissions, given to roles or users\n  \
                 foreach (['{p}.view', '{p}.create', '{p}.update', '{p}.delete'] as $name) {{\n      \
                 Permission::create(['name' => $name]);\n  }}\n\
                 \n  // routes/api.php, inside auth:sanctum\n  \
                 Route::elyraAbilities();   // GET /api/abilities\n\
                 \nAn API Resource may add `'can' => ['update' => …, 'delete' => …]` per record, which the\n\
                 views prefer."
            );
        }
        let channel = crate::resource_backend::channel(path);
        println!(
            "\nFor changes made on the web to show here, Laravel broadcasts them (RFC 0006):\n\
             \n  // app/Models/{ty}.php\n  \
             use Illuminate\\Database\\Eloquent\\BroadcastsEvents;\n  \
             use Illuminate\\Broadcasting\\PrivateChannel;\n\n  \
             class {ty} extends Model\n  {{\n      \
             use BroadcastsEvents;\n\n      \
             public function broadcastOn(string $event): array\n      {{\n          \
             return [new PrivateChannel('{channel}')];\n      }}\n  }}\n\
             \n  // routes/channels.php — who may listen\n  \
             Broadcast::channel('{channel}', fn ($user) => true);",
            ty = model.name
        );
        println!(
            "\nWorking offline (RFC 0007), a save is sent again once the network is back, with the\n\
             same Idempotency-Key. So it isn't made twice, Laravel answers a repeated key from its\n\
             record — the middleware in docs/backend.md (\"Idempotency on the Laravel side\"),\n\
             after auth:sanctum:\n\
             \n  // routes/api.php\n  \
             Route::middleware(['auth:sanctum', Idempotent::class])->group(function () {{ /* … */ }});"
        );
    }
    for hint in resource::wiring_hints(&layout) {
        println!("\n{hint}");
    }
    if opts.presence {
        println!("\n{}", presence_hint(&n.plural));
    }
    if model.reminders && opts.backend.is_none() {
        // Told by the OS when they're due (RFC 0095).
        println!(
            "\nA reminder is told by the OS when it's due (RFC 0095): add\n\n  \
             .provider(elyra::RemindersProvider::new())\n\n\
             to the App in main.rs, and `rata make:reminders` for the user's #/reminders page."
        );
    }
    let router = cfg
        .root
        .join(&cfg.frontend_dir)
        .join("src")
        .join("Router.svelte");
    if views.is_some() && !router.is_file() {
        println!(
            "\nThe views need a router: `rata new` scaffolds `Router.svelte` + `routes.js` \
             since 0.8 — see docs/frontend-runtime.md#routing."
        );
    }
    println!(
        "\nThen: `cargo test {}::` and `rata codegen`{}.",
        n.module,
        if views.is_some() {
            " (the views import the typed `api`)"
        } else {
            ""
        }
    );
    Ok(())
}

fn write_all(dir: &Path, files: &[(String, String)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (file, contents) in files {
        let path = dir.join(file);
        std::fs::write(&path, contents).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("Created {}", path.display());
    }
    Ok(())
}

/// The Svelte half, rendered and checked but not written yet.
struct Views {
    dir: PathBuf,
    files: Vec<(String, String)>,
    /// `lang/en.json` and its merged text (`None`: the labels are already there).
    lang: Option<(PathBuf, Option<String>)>,
}

#[allow(clippy::too_many_arguments)]
fn prepare_views(
    cfg: &Config,
    model: &ModelInfo,
    n: &Names,
    force: bool,
    backend: Option<&str>,
    abilities: bool,
    presence: bool,
    inline: bool,
) -> Result<Views, String> {
    let frontend_src = cfg.root.join(&cfg.frontend_dir).join("src");
    if !frontend_src.is_dir() {
        return Err(format!("no frontend at {}", frontend_src.display()));
    }
    let rel = views::view_dir(Path::new(&cfg.frontend_dir), n);
    let dir = cfg.root.join(&rel);
    if dir.exists() && !force {
        return Err(format!(
            "{} already exists — pass --force to regenerate the views",
            dir.display()
        ));
    }
    let bindings = views::bindings_import(&rel, Path::new(&cfg.codegen_out));
    let en = cfg.root.join("lang").join("en.json");
    let i18n = en.is_file();
    // Over the backend, with abilities: hidden what the user may not do.
    let gate = backend.is_some() && abilities;
    let (files, labels) =
        views::render_with(model, n, &bindings, i18n, backend, gate, presence, inline);
    let lang = if i18n {
        let text = std::fs::read_to_string(&en).map_err(|e| format!("{}: {e}", en.display()))?;
        let merged = views::merge_labels(&text, &n.plural, &labels)
            .map_err(|e| format!("{} {e}", en.display()))?;
        Some((en, merged))
    } else {
        None
    };
    Ok(Views { dir, files, lang })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The test model, parsed.
    pub(crate) fn customer() -> ModelInfo {
        parse(CUSTOMER, "Customer").unwrap()
    }

    const CUSTOMER: &str = r#"
use elyra::Model;
use serde::{Deserialize, Serialize};

#[derive(Model, Serialize, Deserialize, specta::Type, Debug, Default, Clone)]
#[model(table = "customers", timestamps, soft_deletes, has_many(Order, fk = "customer_id"))]
pub struct Customer {
    #[model(id)]
    pub id: i64,
    pub name: String,
    #[model(column = "email_address")]
    pub email: String,
    pub phone: Option<String>,
    pub credit: f64,
    pub visits: i32,
    pub active: bool,
    #[model(cast = json)]
    pub tags: Vec<String>,
    #[model(belongs_to(Team))]
    pub team: Option<Team>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}
"#;

    fn parse(src: &str, name: &str) -> Result<ModelInfo, String> {
        let file = syn::parse_file(src).unwrap();
        let item = file
            .items
            .into_iter()
            .find_map(|i| match i {
                syn::Item::Struct(s) if s.ident == name => Some(s),
                _ => None,
            })
            .unwrap();
        model_info(&item, "crate::customer".into())
    }

    #[test]
    fn reads_the_model() {
        let m = parse(CUSTOMER, "Customer").unwrap();
        assert_eq!(m.table, "customers");
        assert_eq!(m.pk, "id");
        assert!(m.timestamps && m.soft_deletes);
        let editable: Vec<(&str, &str, Kind, bool)> = m
            .editable
            .iter()
            .map(|f| (f.name.as_str(), f.column.as_str(), f.kind, f.nullable))
            .collect();
        assert_eq!(
            editable,
            [
                ("name", "name", Kind::Text, false),
                ("email", "email_address", Kind::Text, false),
                ("phone", "phone", Kind::Text, true),
                ("credit", "credit", Kind::Float, false),
                ("visits", "visits", Kind::Int, false),
                ("active", "active", Kind::Bool, false),
                ("tags", "tags", Kind::Other, false),
            ],
            "no key, no timestamps, no relation"
        );
        assert_eq!(m.editable[6].ty, "Vec<String>");
        assert!(m.columns.contains(&"created_at".to_string()));
        assert!(
            !m.columns.contains(&"deleted_at".to_string()),
            "trashed rows aren't listed"
        );
        assert!(!m.columns.contains(&"team".to_string()));
    }

    #[test]
    fn the_key_must_be_i64() {
        let src = "#[derive(Model)] struct Tag { #[model(id)] slug: String, name: String }";
        assert!(parse(src, "Tag")
            .unwrap_err()
            .contains("needs it to be `i64`"));
        let src = "#[derive(Model)] struct Tag { name: String }";
        assert!(parse(src, "Tag").unwrap_err().contains("no primary key"));
    }

    #[test]
    fn default_table_matches_the_derive() {
        let src = "#[derive(Model)] struct BlogPost { id: i64, title: String }";
        assert_eq!(parse(src, "BlogPost").unwrap().table, "blogpost");
    }

    #[test]
    fn a_generated_resource_is_only_regenerated_with_generate() {
        let root = std::env::temp_dir().join(format!("rata-refuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src");
        let dir = src.join("resources").join("customer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("model.rs"),
            "#[derive(Model, Serialize, Deserialize, Type, Default, Clone)]\n\
             #[model(table = \"customers\", timestamps)]\n\
             pub struct Customer { #[model(id)] pub id: i64, pub name: String, \
             pub created_at: i64, pub updated_at: i64 }\n",
        )
        .unwrap();
        let model = find_model(&src, "Customer").unwrap();
        assert!(
            refuse_generated(&src, &model).is_ok(),
            "no migration: not generated"
        );
        std::fs::write(dir.join("migration.rs"), "").unwrap();
        let err = refuse_generated(&src, &model).unwrap_err();
        assert!(err.contains("--generate <fields> --force"), "{err}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn module_paths() {
        let src = Path::new("/p/src");
        assert_eq!(
            module_path(src, Path::new("/p/src/customer.rs")),
            "crate::customer"
        );
        assert_eq!(
            module_path(src, Path::new("/p/src/models/mod.rs")),
            "crate::models"
        );
        assert_eq!(
            module_path(src, Path::new("/p/src/models/customer.rs")),
            "crate::models::customer"
        );
        assert_eq!(module_path(src, Path::new("/p/src/main.rs")), "crate");
        assert_eq!(
            module_path(src, Path::new("/p/src/resources/team/model.rs")),
            "crate::resources::team",
            "a generated model, through its resource's re-export"
        );
    }

    #[test]
    fn rules_follow_the_types() {
        let m = parse(CUSTOMER, "Customer").unwrap();
        let r: Vec<String> = m.editable.iter().map(|f| rules(f, &m.table)).collect();
        assert_eq!(
            r,
            [
                "required|string",
                "required|string",
                "nullable|string",
                "required|numeric",
                "required|integer",
                "required|boolean",
                "nullable"
            ]
        );
    }

    #[test]
    fn generated_commands_use_the_safety_rails() {
        let m = parse(CUSTOMER, "Customer").unwrap();
        let src = render_commands(&m, &names("Customer"), true);
        for needle in [
            // Each links to its page, for the assistant's panel (RFC 0013).
            "#[command(live, can = \"customers.view\", link = \"/customers\")]\npub async fn customers_index",
            "#[command(live, can = \"customers.view\", link = \"/customers/{id}\")]\npub async fn customers_show",
            "#[command(can = \"customers.create\", link = \"/customers/{result.id}\")]\npub async fn customers_store",
            "#[command(can = \"customers.update\", link = \"/customers/{id}\")]\npub async fn customers_update",
            "#[command(can = \"customers.delete\")]\npub async fn customers_destroy",
            ".filter(|column| SORTABLE.contains(column))",
            ".clamp(1, MAX_PER_PAGE)",
            "const SEARCHABLE: &[&str] = &[\"name\", \"email_address\", \"phone\"];",
            "input.validate(&ctx, &db).await?;\n    input.apply(&mut customer);\n    customer.update(&db)",
            "soft_delete(&db)",
            "use crate::customer::Customer;",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        // Timestamps and the key aren't settable.
        let input = &src[src.find("pub struct CustomerInput").unwrap()..];
        let input = &input[..input.find('}').unwrap()];
        assert!(!input.contains("created_at") && !input.contains("pub id"));

        let open = render_commands(&m, &names("Customer"), false);
        assert!(!open.contains("can ="));
        assert!(
            open.contains("#[command(live, link = \"/customers\")]\npub async fn customers_index")
        );
        assert!(open.contains("#[command]\npub async fn customers_destroy"));
        assert!(render_mod(&customer(), &names("Customer"), false, None)
            .contains("pub const ABILITIES: &[&str] = &[];"));
    }

    #[test]
    fn a_backend_set_s_controller_is_hinted() {
        let hint = update_many_hint(&customer());
        for needle in [
            "public function updateMany(Request $request)\n{\n    return Customer::query()->elyraUpdateMany($request, [\n",
            "            'name' => 'sometimes|required|string',\n",
            "        'columns' => ['name', 'email_address', 'phone', 'credit', 'visits', 'active'],\n",
        ] {
            assert!(hint.contains(needle), "missing {needle:?} in:\n{hint}");
        }
        assert!(
            !hint.contains("{except}") && !hint.contains("tags"),
            "{hint}"
        );
    }

    #[test]
    fn a_backend_list_s_controller_is_hinted() {
        let hint = elyra_list_hint(&customer());
        assert!(
            hint.contains("return Customer::query()->elyraList($request, ["),
            "{hint}"
        );
        assert!(
            hint.contains("'search' => ['name', 'email_address', 'phone'],"),
            "{hint}"
        );
        assert!(
            hint.contains("'filters' => ['name' => 'text', 'email_address' => 'text', 'phone' => 'text', 'credit' => 'range', 'visits' => 'range', 'active' => 'options'],"),
            "{hint}"
        ); // What it may be grouped by (RFC 0074).
        assert!(
            hint.contains(
                "'groups' => ['name', 'email_address', 'phone', 'credit', 'visits', 'active'],"
            ),
            "{hint}"
        );
    }

    #[test]
    fn many_rows_are_set_in_one_command() {
        // RFC 0084: a patch of the plain fields, validated per row, one UPDATE.
        let src = render_commands(&customer(), &names("Customer"), true);
        for needle in [
            "pub struct CustomerPatch {\n",
            "    #[serde(default)]\n    pub name: Option<String>,\n",
            "pub struct CustomerUpdateMany {\n    pub updated: u64,\n",
            "#[command(can = \"customers.update\")]\npub async fn customers_update_many(ctx: Ctx, ids: Vec<i64>, patch: CustomerPatch) -> Result<CustomerUpdateMany> {",
            "        match patch.over(&customer).validate(&ctx, &db).await {",
            "            .where_in(\"id\", passed.clone())\n            .update(&db, &values)\n",
            "            out.push((\"email_address\", Value::from(value.clone())));\n",
            "        values.push((\"updated_at\", Value::from(now)));\n",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        // JSON isn't set by a patch; a unique field is refused for many rows.
        let patch = &src[src.find("pub struct CustomerPatch").unwrap()..];
        let patch = &patch[..patch.find("}\n").unwrap()];
        assert!(!patch.contains("tags"), "{patch}");
        assert!(!src.contains("is unique"), "{src}");
        // Over a backend: PATCH with the ids and the values, and no `{id}` link.
        let backend = crate::resource_backend::render_commands(
            &customer(),
            &names("Customer"),
            true,
            "/api/customers",
        );
        for needle in [
            "#[command(can = \"customers.update\")]\npub async fn customers_update_many(ctx: Ctx, ids: Vec<i64>, patch: CustomerPatch) -> Result<CustomerUpdateMany> {",
            "        .patch(PATH)\n        .body(&Body { ids: &ids, values: patch.given() })\n",
            "        if let Some(value) = &self.name {\n            out.insert(\"name\".into(), serde_json::json!(value));\n        }\n",
            "pub struct CustomerPatch {\n",
        ] {
            assert!(backend.contains(needle), "missing {needle:?} in:\n{backend}");
        }
        // A unique field: refused for more than one row, and each row's own skipped.
        let specs: Vec<String> = ["email:string:unique", "name:string?"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let m = crate::resource_generate::model_from_fields(
            "Member",
            &specs,
            Path::new("/nowhere/src"),
        )
        .unwrap();
        let src = render_commands(&m, &names("Member"), false);
        for needle in [
            "    if ids.len() > 1 && (patch.email.is_some()) {\n",
            "        match patch.over(&member).validate(&ctx, &db, Some(id)).await {",
            "    #[serde(default, deserialize_with = \"given\")]\n    #[specta(type = Option<String>, optional)]\n    pub name: Option<Option<String>>,\n",
            "fn given<'de, D, T>(d: D)",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
    }

    #[test]
    fn a_parent_with_a_resource_is_filtered_by_its_keys() {
        // RFC 0083: picked by searching it, sent as its keys, applied as options.
        let mut m = customer();
        m.editable.push(Field {
            name: "team_id".into(),
            column: "team_id".into(),
            kind: Kind::Int,
            nullable: true,
            ty: "Option<i64>".into(),
            format: Format::Reference,
            unique: false,
            index: false,
            default: None,
            references: Some(Reference {
                model: "Team".into(),
                module: "crate::resources::team".into(),
                table: "teams".into(),
                pk: "id".into(),
                mirror: None,
                view: Some(ParentView {
                    plural: "teams".into(),
                    label: "name".into(),
                }),
            }),
            due: false,
            stages: Vec::new(),
        });
        let src = render_commands(&m, &names("Customer"), true);
        for needle in [
            "    pub team_id: Option<Vec<i64>>,\n",
            "        .filter_options(\"team_id\", filters.team_id)",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        assert!(
            elyra_list_hint(&m).contains("'team_id' => 'options'"),
            "{}",
            elyra_list_hint(&m)
        );
        // Without a resource to search, a parent isn't filtered.
        m.editable
            .last_mut()
            .unwrap()
            .references
            .as_mut()
            .unwrap()
            .view = None;
        assert!(!render_commands(&m, &names("Customer"), true).contains("team_id: Option<Vec"));
    }

    #[test]
    fn a_soft_deleting_resource_has_a_trash() {
        // RFC 0088: the index's `trashed`, and the deleted restored.
        let m = customer();
        assert!(m.soft_deletes);
        let src = render_commands(&m, &names("Customer"), true);
        for needle in [
            "    pub trashed: Option<String>,\n",
            "        Some(\"only\") => rows.only_trashed(),\n",
            "#[command(can = \"customers.update\")]\npub async fn customers_restore_many(ctx: Ctx, ids: Vec<i64>) -> Result<CustomerRestoreMany> {",
            "            .only_trashed()\n            .where_in(\"id\", found.clone())\n            .restore(&db)\n",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        let backend = crate::resource_backend::render_commands(
            &m,
            &names("Customer"),
            true,
            "/api/customers",
        );
        assert!(
            backend.contains(".post(format!(\"{PATH}/restore\"))"),
            "{backend}"
        );
        assert!(
            backend.contains("    pub trashed: Option<String>,\n"),
            "{backend}"
        );
    }

    #[test]
    fn a_resource_with_comments_has_them() {
        // RFC 0092: the flag, the commands, the registration, the card.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            parse_args(&args(&["Customer", "--view", "--comments"]))
                .unwrap()
                .comments
        );
        let m = ModelInfo {
            comments: true,
            ..customer()
        };
        let n = names("Customer");
        let src = render_commands(&m, &n, true);
        assert!(src.contains("#[command(live, can = \"customers.view\")]\npub async fn customers_comments(ctx: Ctx, id: i64, before: Option<i64>)"), "{src}");
        assert!(src.contains("elyra::db::comments::post(&db, <Customer as elyra::Model>::TABLE, &id.to_string(), title.as_deref(), &body)"), "{src}");
        assert!(
            src.contains("let moderate = elyra::security::may(&ctx, \"comments.moderate\");"),
            "{src}"
        );
        assert!(
            src.contains("async fn customers_comment_of(db: &Database, id: i64, comment: i64)"),
            "{src}"
        );
        let registry = render_mod(&m, &n, true, None);
        assert!(registry.contains("customers_comment_delete,"), "{registry}");
        assert!(!registry.contains("customers_comment_people"), "{registry}");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains(".get(format!(\"{PATH}/{id}/comments/people\"))"),
            "{backend}"
        );
        assert!(
            backend.contains(".patch(format!(\"{PATH}/{id}/comments/{comment}\"))"),
            "{backend}"
        );
        assert!(
            render_mod(&m, &n, true, Some("/api/customers")).contains("customers_comment_people,")
        );
        let model = crate::resource_generate::render_model(&m, &n);
        assert!(model.contains("timestamps, comments)]"), "{model}");

        // Locally the app's own, read again by its live query; over Laravel,
        // the user's, the record's channel, and who may be mentioned.
        let (files, _) = crate::resource_views::render(&m, &n, "../../bindings", false, None);
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(
            show.contains("const talk = $derived(live.customers_comments(id, null));"),
            "{show}"
        );
        assert!(
            show.contains("onpost={(body) => api.customers_comment(id, body)}"),
            "{show}"
        );
        assert!(
            show.contains("me={null}\n      watch={$talk.value}"),
            "{show}"
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let remote = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(remote.contains("import { auth, "), "{remote}");
        assert!(remote.contains("me={$auth.user?.id}"), "{remote}");
        assert!(remote.contains("channel={`customers.${id}`}"), "{remote}");
        assert!(
            remote.contains("people={(search) => api.customers_comment_people(id, search)}"),
            "{remote}"
        );
        assert!(!remote.contains("const talk"), "{remote}");
        // RFC 0093: offline, its writes wait in the outbox, shown by the card.
        assert_eq!(
            backend.matches(".queue_offline()").count(),
            3 + 3,
            "{backend}"
        );
        assert!(
            remote.contains("const queued = $derived($outbox.filter((w) => w.path.split(\"?\")[0].startsWith(`/api/customers/${id}/comments`)));"),
            "{remote}"
        );
        assert!(remote.contains("  {queued}\n"), "{remote}");
        assert!(remote.contains("navigate, outbox, toast"), "{remote}");
        assert!(!remote.contains("<Tabs"), "{remote}");

        // With the history too: one Activity card, a tab each.
        let both = ModelInfo {
            history: true,
            comments: true,
            ..customer()
        };
        let (files, _) = crate::resource_views::render(&both, &n, "../../bindings", false, None);
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(
            show.contains("Spinner, Tabs } from \"@elyra/ui\""),
            "{show}"
        );
        assert!(show.contains("let tab = $state(\"comments\");"), "{show}");
        assert!(
            show.contains("<Card title={\"Activity\"}>\n    <Tabs\n      bind:value={tab}"),
            "{show}"
        );
        assert!(
            show.contains("{#if shown === \"comments\"}\n          <Comments\n"),
            "{show}"
        );
        assert!(show.contains("{:else}\n          <History\n"), "{show}");
        assert_eq!(show.matches("<Card title=").count(), 2, "{show}");
    }

    #[test]
    fn a_due_date_over_laravel() {
        // RFC 0106: `due_on:due`, a date read as a deadline: its badge, the
        // server's `due` filter, *Overdue*; refused without --backend.
        let mut m = customer();
        m.editable.insert(
            1,
            Field {
                name: "due_on".into(),
                column: "due_on".into(),
                kind: Kind::Text,
                nullable: true,
                ty: "Option<String>".into(),
                format: Format::Date,
                unique: false,
                index: false,
                default: None,
                references: None,
                due: true,
                stages: Vec::new(),
            },
        );
        assert_eq!(m.editable[1].filter(), Some(Filter::Due));
        let hint = elyra_list_hint(&m);
        assert!(hint.contains("'due_on' => 'due'"), "{hint}");
        let parts = filters_parts(&m, "Customer", "elyra::filter").unwrap();
        assert!(
            parts.strukt.contains("pub due_on: Option<Vec<String>>,"),
            "{}",
            parts.strukt
        );
        let n = names("Customer");
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let file = |name: &str| files.iter().find(|(f, _)| f == name).unwrap().1.clone();
        let index = file("Index.svelte");
        for part in [
            "DueBadge, Empty, Table } from \"@elyra/ui\"",
            "{#if col.key === \"name\"}",
            "<DueBadge due={row.due_on} />",
            "filter: { options: [[\"overdue\", \"Overdue\"], [\"today\", \"Due today\"], [\"week\", \"Due this week\"], [\"none\", \"No due date\"]] }",
            "else filters.due_on = [\"overdue\"];",
            "onclick={toggleOverdue}>Overdue</Button>",
        ] {
            assert!(index.contains(part), "{part}: {index}");
        }
        let show = file("Show.svelte");
        assert!(show.contains("<DueBadge due={record.due_on} />"), "{show}");
        assert!(show.contains("DueBadge, "), "{show}");
        // Locally, no due date: the deadline is the server's.
        let (files, _) = crate::resource_views::render(&m, &n, "../../bindings", false, None);
        let index = files
            .iter()
            .find(|(f, _)| f == "Index.svelte")
            .unwrap()
            .1
            .clone();
        assert!(!index.contains("toggleOverdue"), "{index}");
        // Past the first five columns, the due date is the last one.
        let mut wide = m;
        let due = wide.editable.remove(1);
        for i in 0..6 {
            wide.editable.push(Field {
                name: format!("extra{i}"),
                column: format!("extra{i}"),
                kind: Kind::Text,
                nullable: true,
                ty: "Option<String>".into(),
                format: Format::Plain,
                unique: false,
                index: false,
                default: None,
                references: None,
                due: false,
                stages: Vec::new(),
            });
        }
        wide.editable.push(due);
        let (wide, _) = crate::resource_views::render(
            &wide,
            &n,
            "../../bindings",
            false,
            Some("/api/customers"),
        );
        let wide = &wide.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        assert!(wide.contains("<DueBadge due={row.due_on} />"), "{wide}");
    }

    #[test]
    fn a_stage_over_laravel() {
        // RFC 0107: `stage:stage(new,open,solved)`, moved by its button, not
        // typed; the badge, the *Stage* filter, the commands; refused
        // without --backend.
        let mut m = customer();
        m.editable.insert(
            1,
            Field {
                name: "stage".into(),
                column: "stage".into(),
                kind: Kind::Text,
                nullable: false,
                ty: "String".into(),
                format: Format::Short,
                unique: false,
                index: false,
                default: None,
                references: None,
                due: false,
                stages: vec!["new".into(), "open".into(), "solved".into()],
            },
        );
        assert_eq!(m.editable[1].filter(), Some(Filter::Stage));
        assert_eq!(m.editable[1].edit(), None);
        assert!(!patchable(&m.editable[1]));
        let hint = elyra_list_hint(&m);
        assert!(hint.contains("'stage' => 'stage'"), "{hint}");
        let parts = filters_parts(&m, "Customer", "elyra::filter").unwrap();
        assert!(
            parts.strukt.contains("pub stage: Option<Vec<String>>,"),
            "{}",
            parts.strukt
        );
        let n = names("Customer");
        let commands = crate::resource_backend::render_commands(&m, &n, false, "/api/customers");
        for part in [
            "pub async fn customers_stage(ctx: Ctx, id: i64) -> Result<serde_json::Value> {",
            "pub async fn customers_move(ctx: Ctx, id: i64, to: String) -> Result<serde_json::Value> {",
            ".post(format!(\"{PATH}/{id}/stage\"))",
            "ctx.dispatch(CustomerUpdated { customer }).await?;",
        ] {
            assert!(commands.contains(part), "{part}: {commands}");
        }
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let file = |name: &str| files.iter().find(|(f, _)| f == name).unwrap().1.clone();
        let index = file("Index.svelte");
        for part in [
            "Empty, StageBadge, Table } from \"@elyra/ui\"",
            "<StageBadge stage={row.stage} />",
            "filter: { options: [[\"_open\", \"Open\"], [\"_closed\", \"Closed\"], [\"new\", \"New\"], [\"open\", \"Open\"], [\"solved\", \"Solved\"]] }",
        ] {
            assert!(index.contains(part), "{part}: {index}");
        }
        // Not edited in the table.
        assert!(!index.contains("key: \"stage\", label: \"Stage\", filter: { options: [[\"_open\", \"Open\"], [\"_closed\", \"Closed\"], [\"new\", \"New\"], [\"open\", \"Open\"], [\"solved\", \"Solved\"]] }, groupable: true, edit:"), "{index}");
        let show = file("Show.svelte");
        assert!(
            show.contains("<Stage of={() => api.customers_stage(id)} onmove={(to) => api.customers_move(id, to)} />"),
            "{show}"
        );
        assert!(show.contains("Spinner, Stage"), "{show}");
        let form = file("Form.svelte");
        assert!(!form.contains("name=\"stage\""), "{form}");
        // A new one starts as the first stage.
        assert!(form.contains("stage: \"new\""), "{form}");
    }

    #[test]
    fn a_board_over_laravel() {
        // RFC 0108: `--board` with a stage: the list by its stages at
        // `/customers/board`, the command, the hint; over the backend only.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let err =
            parse_args(&args(&["Customer", "--generate", "name:string", "--board"])).unwrap_err();
        assert!(err.contains("--board is a list by its stages"), "{err}");
        let mut m = customer();
        m.board = true;
        m.editable.push(Field {
            name: "stage".into(),
            column: "stage".into(),
            kind: Kind::Text,
            nullable: false,
            ty: "String".into(),
            format: Format::Short,
            unique: false,
            index: false,
            default: None,
            references: None,
            due: false,
            stages: vec!["new".into(), "solved".into()],
        });
        let hint = elyra_list_hint(&m);
        assert!(hint.contains("      'board' => 'stage',\n  ]);"), "{hint}");
        let n = names("Customer");
        let commands = crate::resource_backend::render_commands(&m, &n, false, "/api/customers");
        assert!(
            commands.contains("pub async fn customers_board(ctx: Ctx, query: CustomerQuery, stage: Option<String>, page: Option<i64>) -> Result<serde_json::Value> {"),
            "{commands}"
        );
        assert!(
            commands.contains("#[command(live)]\npub async fn customers_board("),
            "{commands}"
        );
        // Its times in stage (RFC 0110).
        assert!(
            commands.contains("#[command(live)]\npub async fn customers_stage_times(ctx: Ctx, query: CustomerQuery, from: Option<i64>, to: Option<i64>) -> Result<serde_json::Value> {"),
            "{commands}"
        );
        assert!(
            commands.contains(".query(&Period { times: 1, from, to })"),
            "{commands}"
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let file = |name: &str| files.iter().find(|(f, _)| f == name).unwrap().1.clone();
        let routes = file("index.js");
        assert!(
            routes.contains("\"/customers/board\": () => import(\"./Index.svelte\"),"),
            "{routes}"
        );
        assert!(
            routes.contains("\"/customers/board/times\": () => import(\"./Index.svelte\"),"),
            "{routes}"
        );
        let index = file("Index.svelte");
        for part in [
            "import { Board, Button, Callout, Empty, Input, StageBadge, StageTimes, Table } from \"@elyra/ui\";",
            "const boardMode = $derived(($route.path ?? \"\").endsWith(\"/board\"));",
            "const board = $derived(boardMode ? live.customers_board(query, null, null) : null);",
            "aria-pressed={boardMode} href=\"/customers/board\">Board</Button>",
            "{#if boardMode}",
            "board={$board?.value ?? null}",
            "title={(r) => r.name}",
            "onmove={(r, to) => api.customers_move(r.id, to)}",
            "onmore={(key, page) => api.customers_board(query, key, page)}",
            "  </Table>\n{/if}\n</div>",
            // RFC 0110: the times, by a period.
            "const timesMode = $derived(($route.path ?? \"\").endsWith(\"/board/times\"));",
            "const times = $derived(timesMode ? live.customers_stage_times(query, periodFrom(period), null) : null);",
            "aria-pressed={timesMode} href=\"/customers/board/times\">Times</Button>",
            "{:else if timesMode}",
            "<StageTimes times={$times?.value ?? null} />",
        ] {
            assert!(index.contains(part), "{part}: {index}");
        }
        // Without --board, none of it.
        m.board = false;
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let index = &files.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        assert!(!index.contains("boardMode"), "{index}");
    }

    #[test]
    fn a_team_on_a_record_over_laravel() {
        // RFC 0102: `queue_id:team`, picked from the teams, shown by name,
        // filtered, and taken by one of it; refused without --backend.
        let field = |name: &str, format: Format| Field {
            name: name.into(),
            column: name.into(),
            kind: Kind::Text,
            nullable: true,
            ty: "Option<String>".into(),
            format,
            unique: false,
            index: false,
            default: None,
            references: None,
            due: false,
            stages: Vec::new(),
        };
        let mut m = customer();
        m.editable.insert(1, field("queue_id", Format::Team));
        m.editable.insert(2, field("handler_id", Format::Person));
        let n = names("Customer");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        for part in [
            "pub async fn customers_teams(ctx: Ctx, search: String) -> Result<Vec<elyra::db::history::Actor>> {",
            ".get(\"/api/elyra/teams\")",
            "pub async fn customers_team(ctx: Ctx, id: String)",
            "pub async fn customers_take(ctx: Ctx, id: i64) -> Result<Customer> {",
            ".post(format!(\"{PATH}/{id}/take\"))",
        ] {
            assert!(backend.contains(part), "{part}: {backend}");
        }
        let registry = render_mod(&m, &n, true, Some("/api/customers"));
        assert!(
            registry
                .contains("customers_teams,\n        customers_team,\n        customers_take,\n"),
            "{registry}"
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let file = |name: &str| files.iter().find(|(f, _)| f == name).unwrap().1.clone();
        let index = file("Index.svelte");
        assert!(
            index.contains("ref: { search: (search) => api.customers_teams(search), find: (id) => api.customers_team(id), value: \"id\", label: \"name\" }"),
            "{index}"
        );
        let form = file("Form.svelte");
        assert!(
            form.contains("queue_id: (search) => api.customers_teams(search),"),
            "{form}"
        );
        assert!(
            form.contains(
                "api.customers_team(record.queue_id).then((p) => (names.queue_id = p.name))"
            ),
            "{form}"
        );
        let show = file("Show.svelte");
        assert!(
            show.contains(", TakeIt, Team } from \"@elyra/ui\""),
            "{show}"
        );
        assert!(
            show.contains("<Team team={record.queue_id == null ? null : { id: record.queue_id, name: names.queue_id ?? `#${record.queue_id}` }} />"),
            "{show}"
        );
        assert!(
            show.contains("<TakeIt can={record.queue_id != null && !record.handler_id} ontake={() => api.customers_take(id)} />"),
            "{show}"
        );
        // Without a person field, a team and no taking.
        let mut only = customer();
        only.editable.insert(1, field("queue_id", Format::Team));
        let backend = crate::resource_backend::render_commands(&only, &n, true, "/api/customers");
        assert!(!backend.contains("customers_take"), "{backend}");
    }

    #[test]
    fn a_person_on_a_record_over_laravel() {
        // RFC 0096: `handler_id:user`, picked from the people, shown by name,
        // filtered, with *Assigned to me*; refused without --backend.
        let mut m = customer();
        // Second, so the list shows it.
        m.editable.insert(
            1,
            Field {
                name: "handler_id".into(),
                column: "handler_id".into(),
                kind: Kind::Text,
                nullable: true,
                ty: "Option<String>".into(),
                format: Format::Person,
                unique: false,
                index: false,
                default: None,
                references: None,
                due: false,
                stages: Vec::new(),
            },
        );
        let n = names("Customer");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains("pub async fn customers_people(ctx: Ctx, search: String) -> Result<Vec<elyra::db::history::Actor>> {"),
            "{backend}"
        );
        assert!(backend.contains(".get(\"/api/elyra/people\")"), "{backend}");
        assert!(
            backend.contains("pub async fn customers_person(ctx: Ctx, id: String)"),
            "{backend}"
        );
        let registry = render_mod(&m, &n, true, Some("/api/customers"));
        assert!(
            registry.contains("customers_people,\n        customers_person,\n"),
            "{registry}"
        );
        assert!(!render_mod(&m, &n, true, None).contains("customers_people"));

        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let file = |name: &str| files.iter().find(|(f, _)| f == name).unwrap().1.clone();
        let index = file("Index.svelte");
        assert!(
            index.contains("ref: { search: (search) => api.customers_people(search), find: (id) => api.customers_person(id), value: \"id\", label: \"name\" }"),
            "{index}"
        );
        assert!(index.contains("import { auth, "), "{index}");
        assert!(
            index.contains("filters.handler_id = [String($auth.user?.id)];"),
            "{index}"
        );
        assert!(
            index.contains("aria-pressed={mine} onclick={toggleMine}>Assigned to me</Button>"),
            "{index}"
        );
        let form = file("Form.svelte");
        assert!(
            form.contains("<Combobox bind:value={form.handler_id} bind:label={names.handler_id} options={parents.handler_id} optionValue=\"id\" optionLabel=\"name\" />"),
            "{form}"
        );
        assert!(
            form.contains("handler_id: (search) => api.customers_people(search),"),
            "{form}"
        );
        assert!(
            form.contains(
                "api.customers_person(record.handler_id).then((p) => (names.handler_id = p.name))"
            ),
            "{form}"
        );
        let show = file("Show.svelte");
        assert!(show.contains("Card, Person, Spinner"), "{show}");
        assert!(show.contains("<Person person={record.handler_id == null ? null : { id: record.handler_id, name: names.handler_id ?? `#${record.handler_id}` }} />"), "{show}");
        assert!(
            show.contains(
                "api.customers_person(handler_id).then((p) => (names.handler_id = p.name))"
            ),
            "{show}"
        );
        assert!(!show.contains("import { href"), "{show}");
    }

    #[test]
    fn a_resource_with_reminders_has_them() {
        // RFC 0095: the flag, the commands (local and over Laravel), the
        // registration, the model's attribute, the header's Remind.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            parse_args(&args(&["Customer", "--view", "--remind"]))
                .unwrap()
                .remind
        );
        let m = ModelInfo {
            reminders: true,
            ..customer()
        };
        let n = names("Customer");
        let src = render_commands(&m, &n, true);
        assert!(src.contains("#[command(live, can = \"customers.view\")]\npub async fn customers_reminders(ctx: Ctx, id: i64)"), "{src}");
        assert!(
            src.contains("elyra::db::reminders::set(&db, <Customer as elyra::Model>::TABLE, &id.to_string(), title.as_deref(), at, &note)"),
            "{src}"
        );
        assert!(
            src.contains("async fn customers_reminder_of(db: &Database, id: i64, reminder: i64)"),
            "{src}"
        );
        let registry = render_mod(&m, &n, true, None);
        assert!(
            registry.contains("customers_reminders,\n        customers_remind,\n        customers_reminder_done,\n        customers_reminder_delete,\n"),
            "{registry}"
        );
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains(".post(format!(\"{PATH}/{id}/reminders\"))"),
            "{backend}"
        );
        assert!(
            backend.contains(".patch(format!(\"/api/elyra/reminders/{reminder}\"))"),
            "{backend}"
        );
        assert!(
            backend.contains(".delete(format!(\"/api/elyra/reminders/{reminder}\"))"),
            "{backend}"
        );
        let model = crate::resource_generate::render_model(&m, &n);
        assert!(model.contains("timestamps, reminders)]"), "{model}");
        let (files, _) = crate::resource_views::render(&m, &n, "../../bindings", false, None);
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(show.contains("Card, Remind, Spinner }"), "{show}");
        assert!(
            show.contains("{#snippet actions()}<Remind of={() => api.customers_reminders(id)} onremind={(at, note) => api.customers_remind(id, at, note)}"),
            "{show}"
        );
        // Without it, none of it.
        assert!(!render_commands(&customer(), &n, true).contains("reminder"));
    }

    #[test]
    fn a_resource_watched_over_laravel() {
        // RFC 0094: the flag (with --backend only), the commands, the
        // registration, the toggle in the detail view's header.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let err = parse_args(&args(&["Customer", "--view", "--watch"])).unwrap_err();
        assert!(err.contains("--watch tells a record's watchers"), "{err}");
        assert!(
            parse_args(&args(&[
                "Customer",
                "--generate",
                "name:string",
                "--backend",
                "/api/customers",
                "--watch"
            ]))
            .unwrap()
            .watch
        );
        let m = ModelInfo {
            watch: true,
            ..customer()
        };
        let n = names("Customer");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains(
                "pub async fn customers_watching(ctx: Ctx, id: i64) -> Result<Watching> {"
            ),
            "{backend}"
        );
        assert!(
            backend.contains(
                "pub async fn customers_watch(ctx: Ctx, id: i64, on: bool) -> Result<Watching> {"
            ),
            "{backend}"
        );
        assert!(backend.contains("backend.put(path)"), "{backend}");
        assert!(backend.contains("pub struct Watching {"), "{backend}");
        let registry = render_mod(&m, &n, true, Some("/api/customers"));
        assert!(
            registry.contains("customers_watching,\n        customers_watch,\n"),
            "{registry}"
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(
            show.contains("Spinner, Watch } from \"@elyra/ui\""),
            "{show}"
        );
        assert!(
            show.contains("{#snippet actions()}<Watch of={() => api.customers_watching(id)} onwatch={(on) => api.customers_watch(id, on)} />{/snippet}"),
            "{show}"
        );
        // Without it, none of it.
        let plain =
            crate::resource_backend::render_commands(&customer(), &n, true, "/api/customers");
        assert!(!plain.contains("watch"), "{plain}");
    }

    #[test]
    fn a_resource_approved_over_laravel() {
        // RFC 0097: the flag (with --backend only), the commands with the
        // people to ask, the registration, the card.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let err = parse_args(&args(&["Customer", "--view", "--approval"])).unwrap_err();
        assert!(err.contains("--approval is between two people"), "{err}");
        let m = ModelInfo {
            approval: true,
            board: false,
            ..customer()
        };
        let n = names("Customer");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        for command in [
            "pub async fn customers_approval(ctx: Ctx, id: i64)",
            "pub async fn customers_ask_approval(ctx: Ctx, id: i64, person: String, note: String, then: Vec<String>)",
            ".body(&serde_json::json!({ \"people\": people, \"note\": note }))",
            "pub async fn customers_approve(ctx: Ctx, id: i64)",
            "pub async fn customers_decline(ctx: Ctx, id: i64, reason: String)",
            "pub async fn customers_withdraw_approval(ctx: Ctx, id: i64)",
            "pub async fn customers_approve_many(ctx: Ctx, ids: Vec<i64>)",
            "pub async fn customers_decline_many(ctx: Ctx, ids: Vec<i64>, reason: String)",
            ".post(format!(\"{PATH}/approvals/approve\"))",
            // *Approve* in the OS's notice (RFC 0103), for this model's only.
            "pub fn customers_notices(",
            "actions.on(\"approval:customers\", \"approve\", \"Approve\", |ctx, notice| async move {",
            "customers_approve::run(ctx, notice.record_id()?).await.map(|_| ())",
            "pub async fn customers_people(ctx: Ctx, search: String)",
        ] {
            assert!(backend.contains(command), "{command}: {backend}");
        }
        let registry = render_mod(&m, &n, true, Some("/api/customers"));
        assert!(
            registry.contains("customers_withdraw_approval,\n        customers_approve_many,\n        customers_decline_many,\n        customers_people,\n"),
            "{registry}"
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(
            show.contains("import { Approval, Button, Callout, Card,"),
            "{show}"
        );
        assert!(
            show.contains("onask={(person, note, then) => api.customers_ask_approval(id, person, note, then)}"),
            "{show}"
        );
        assert!(
            show.contains("people={(search) => api.customers_people(search)}"),
            "{show}"
        );
        assert!(
            !crate::resource_backend::render_commands(&customer(), &n, true, "/api/customers")
                .contains("approval")
        );
    }

    #[test]
    fn waiting_for_me_in_a_resource_list() {
        // RFC 0098: the list's filter by the approvals, sent and allowed, the
        // button, the column and its badge.
        let m = ModelInfo {
            approval: true,
            board: false,
            ..customer()
        };
        let n = names("Customer");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains("    pub approval: Option<Vec<String>>,\n}"),
            "{backend}"
        );
        assert!(
            elyra_list_hint(&m).contains("'approval' => 'approval']"),
            "{}",
            elyra_list_hint(&m)
        );
        let (files, _) =
            crate::resource_views::render(&m, &n, "../../bindings", false, Some("/api/customers"));
        let index = &files.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        for part in [
            "import { ApprovalBadge, ApproveMany, Button,",
            // Many approved or declined at once, the selected (RFC 0100).
            "    select\n",
            "{#snippet bulk(ids, clear)}\n      <ApproveMany {ids} onapprove={(ids) => api.customers_approve_many(ids)} ondecline={(ids, reason) => api.customers_decline_many(ids, reason)} {clear} />\n    {/snippet}",
            "aria-pressed={waitingForMe} onclick={toggleWaitingForMe}>Waiting for me</Button>",
            "else filters.approval = [\"mine\"];",
            "{ key: \"approval\", label: \"Approval\", sortable: false, filter: { options: [[\"mine\", \"Waiting for me\"], [\"waiting\", \"Waiting\"], [\"approved\", \"Approved\"], [\"declined\", \"Declined\"], [\"none\", \"Not sent for approval\"]] } },",
            "{:else if col.key === \"approval\"}<ApprovalBadge approval={$list.value?.approvals?.[row.id] ?? null} />\n      {/if}",
        ] {
            assert!(index.contains(part), "{part}: {index}");
        }
        // Without it, none of it.
        let (files, _) = crate::resource_views::render(
            &customer(),
            &n,
            "../../bindings",
            false,
            Some("/api/customers"),
        );
        let index = &files.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        assert!(!index.contains("approval"), "{index}");
        assert!(!elyra_list_hint(&customer()).contains("approval"));
    }

    #[test]
    fn a_resource_with_history_shows_it() {
        // RFC 0089: the flag, the command, the registration, the card.
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            parse_args(&args(&["Customer", "--view", "--history"]))
                .unwrap()
                .history
        );
        let m = ModelInfo {
            history: true,
            ..customer()
        };
        let n = names("Customer");
        let src = render_commands(&m, &n, true);
        assert!(
            src.contains("pub async fn customers_history(ctx: Ctx, id: i64, before: Option<i64>) -> Result<Vec<elyra::db::history::Line>> {"),
            "{src}"
        );
        assert!(src.contains("elyra::db::history::lines(&db, <Customer as elyra::Model>::TABLE, &id.to_string(), before, 25)"), "{src}");
        let backend = crate::resource_backend::render_commands(&m, &n, true, "/api/customers");
        assert!(
            backend.contains(".get(format!(\"{PATH}/{id}/history\"))"),
            "{backend}"
        );
        // RFC 0091: a value put back, with the update ability.
        assert!(src.contains("#[command(can = \"customers.update\")]\npub async fn customers_put_back(ctx: Ctx, id: i64, line: i64, fields: Vec<String>)"), "{src}");
        assert!(
            src.contains("Customer::query().put_back(&db, id, line, &fields)"),
            "{src}"
        );
        // Each row put back is told as its update is.
        assert!(
            src.contains("ctx.dispatch(CustomerUpdated { customer }).await?;\n        }\n    }\n    Ok(done)"),
            "{src}"
        );
        assert!(
            src.contains("Customer::query().put_back_batch(&db, &batch)"),
            "{src}"
        );
        assert!(
            backend.contains(".post(format!(\"{PATH}/{id}/history/{line}/put-back\"))"),
            "{backend}"
        );
        assert!(
            backend.contains(".post(format!(\"{PATH}/history/batches/{batch}/put-back\"))"),
            "{backend}"
        );
        let (files, _) = crate::resource_views::render(&m, &n, "../../bindings", false, None);
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(
            show.contains(
                "onputback={(line, fields) => api.customers_put_back(id, line.id, fields)}"
            ),
            "{show}"
        );
        assert!(
            show.contains("onputbackbatch={(line) => api.customers_put_back_batch(line.batch)}"),
            "{show}"
        );
        assert!(show.contains("fields={{ name: \"Name\""), "{show}");
        assert!(
            show.contains("import { Button, Callout, Card, History, Spinner }"),
            "{show}"
        );
        // Without it, none of that.
        let plain = render_commands(&customer(), &n, true);
        assert!(!plain.contains("_history"), "{plain}");
    }

    #[test]
    fn the_list_filters_by_typed_fields() {
        let src = render_commands(&customer(), &names("Customer"), true);
        for needle in [
            "use elyra::db::filter::Range;\n",
            "    /// The list's filters, by column (RFC 0069).\n    pub filters: Option<CustomerFilters>,\n",
            "#[serde(default)]\npub struct CustomerFilters {\n    pub name: Option<String>,\n    #[serde(rename = \"email_address\")]\n    pub email: Option<String>,\n    pub phone: Option<String>,\n    pub credit: Option<Range<f64>>,\n    pub visits: Option<Range<i64>>,\n    pub active: Option<Vec<bool>>,\n}\n",
            "    let filters = query.filters.unwrap_or_default();\n    let rows = rows\n        .filter_text(\"name\", filters.name)\n        .filter_text(\"email_address\", filters.email)\n",
            "        .filter_options(\"active\", filters.active);\n",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        // No filter on a JSON cast or a relation.
        let filters = &src[src.find("pub struct CustomerFilters").unwrap()..];
        let filters = &filters[..filters.find('}').unwrap()];
        assert!(!filters.contains("tags") && !filters.contains("team"));
        // A model with nothing to filter has no filters.
        let blob = parse(
            "#[derive(Model)] struct Blob { id: i64, #[model(cast = json)] data: Vec<String> }",
            "Blob",
        )
        .unwrap();
        let src = render_commands(&blob, &names("Blob"), false);
        assert!(
            !src.contains("filters") && !src.contains("elyra::db::filter"),
            "{src}"
        );
    }

    #[test]
    fn the_doc_comments_tell_a_model_what_the_arguments_do() {
        let src = render_commands(&customer(), &names("Customer"), true);
        for needle in [
            "/// A page of customers, searched and sorted. `search` matches `name`, `email_address`, `phone`;\n\
             /// `sort` is one of `id`, ",
            "`direction` is `asc` or `desc`;\n/// `group`, one of the same, groups the page by it (RFC 0074);\n/// `per_page` is at most 100.",
            "/// One customer, by its `id`.",
            "/// Create a customer. Required: `name`, `email`, `credit`, `visits`, `active`.",
            "/// Update the customer with this `id`, with the same rules as create: send\n\
             /// every required field.",
            "/// Soft-delete the customer with this `id`: it's hidden from the list and\n/// `show`, but kept.",
        ] {
            assert!(src.contains(needle), "missing {needle:?} in:\n{src}");
        }
        let note = parse(
            "#[derive(Model)] struct Note { id: i64, body: Option<String> }",
            "Note",
        )
        .unwrap();
        let out = render_commands(&note, &names("Note"), true);
        assert!(out.contains("/// Delete the note with this `id`. It can't be undone."));
        assert!(
            out.contains("/// Create a note.\n"),
            "nothing required: {out}"
        );
        let tally = parse(
            "#[derive(Model)] struct Tally { id: i64, count: i32 }",
            "Tally",
        )
        .unwrap();
        let out = render_commands(&tally, &names("Tally"), true);
        assert!(out.contains("`search` matches nothing yet;"), "{out}");
    }

    #[test]
    fn a_hard_delete_without_soft_deletes() {
        let src = "#[derive(Model)] struct Note { id: i64, body: String }";
        let m = parse(src, "Note").unwrap();
        let out = render_commands(&m, &names("Note"), true);
        assert!(out.contains("let note = find(&db, id).await?;\n    note.delete(&db).await?;"));
    }

    #[test]
    fn the_views_need_elyra_ui() {
        assert!(has_elyra_ui(
            r#"{"dependencies":{"@elyra/runtime":"x","@elyra/ui":"y"}}"#
        ));
        assert!(has_elyra_ui(r#"{"devDependencies":{"@elyra/ui":"y"}}"#));
    }

    #[test]
    fn a_parent_with_a_resource_has_a_view() {
        let src = std::env::temp_dir().join(format!("rata-parent-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        let team = |fields: Vec<Field>| ModelInfo {
            name: "Team".into(),
            module: "crate::resources::team".into(),
            table: "teams".into(),
            pk: "id".into(),
            timestamps: true,
            soft_deletes: false,
            history: false,
            comments: false,
            reminders: false,
            watch: false,
            approval: false,
            board: false,
            editable: fields,
            columns: vec![],
            generated: true,
        };
        let text = |name: &str, nullable: bool| {
            Field::plain(
                name.into(),
                name.into(),
                Kind::Text,
                nullable,
                "String".into(),
            )
        };
        let mut logo = text("logo", false);
        logo.format = Format::File;
        // A file's name isn't the team's name.
        let with = team(vec![logo, text("motto", true), text("name", false)]);
        // No commands file: no resource.
        assert!(ParentView::find(&src, &with).is_none());
        let dir = src.join("resources/team");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("commands.rs"),
            "pub async fn teams_index(ctx: Ctx) {}",
        )
        .unwrap();
        // An index but no show isn't enough, nor a show but no index.
        assert!(ParentView::find(&src, &with).is_none());
        std::fs::write(
            dir.join("commands.rs"),
            "pub async fn teams_show(ctx: Ctx, id: i64) {}",
        )
        .unwrap();
        assert!(ParentView::find(&src, &with).is_none());
        std::fs::write(
            dir.join("commands.rs"),
            "pub async fn teams_index(ctx: Ctx) {}\npub async fn teams_show(ctx: Ctx, id: i64) {}",
        )
        .unwrap();
        let view = ParentView::find(&src, &with).unwrap();
        assert_eq!(
            (view.plural.as_str(), view.label.as_str()),
            ("teams", "name")
        );
        // Only nullable text: the first. No text: the key.
        assert_eq!(
            ParentView::find(&src, &team(vec![text("motto", true)]))
                .unwrap()
                .label,
            "motto"
        );
        assert_eq!(ParentView::find(&src, &team(vec![])).unwrap().label, "id");
        std::fs::remove_dir_all(&src).unwrap();
    }

    #[test]
    fn an_installed_ui_without_the_component_is_lacking() {
        let dir = std::env::temp_dir().join(format!("rata-ui-lacks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Not installed yet: `npm install` brings the current one.
        assert!(!installed_ui_lacks(&dir, "FileField"));
        let src = dir.join("node_modules/@elyra/ui/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("Select.svelte"), "").unwrap();
        assert!(installed_ui_lacks(&dir, "FileField"));
        std::fs::write(src.join("FileField.svelte"), "").unwrap();
        assert!(!installed_ui_lacks(&dir, "FileField"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!has_elyra_ui(r#"{"dependencies":{"@elyra/runtime":"x"}}"#));
        assert!(!has_elyra_ui("not json"));
    }

    #[test]
    fn missing_dependencies_are_listed() {
        let bare = "[package]\nname = \"a\"\n[dependencies]\nelyra = { path = \"x\" }\n";
        let missing = missing_dependencies(bare, false, false);
        assert_eq!(missing.len(), 3, "{missing:?}");
        let ready = "[dependencies]\nelyra = { path = \"x\", features = [\"database\"] }\n\
                     serde_json = \"1\"\n[dev-dependencies]\n\
                     tokio = { version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }\n";
        assert!(missing_dependencies(ready, false, false).is_empty());
    }

    #[test]
    fn flags() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = parse_args(&args(&["blog_post", "--no-abilities", "--dry-run"])).unwrap();
        assert_eq!(o.model, "BlogPost");
        assert!(!o.abilities && o.dry_run && !o.force);
        assert!(parse_args(&args(&["Customer", "--view"])).unwrap().view);
        // --presence is Laravel's: with --backend only.
        let err = parse_args(&args(&["Customer", "--view", "--presence"])).unwrap_err();
        assert!(err.contains("goes with `--backend`"), "{err}");
        // --inline edits the list's cells: it writes the views (RFC 0078).
        assert!(
            parse_args(&args(&["Customer", "--view", "--inline"]))
                .unwrap()
                .inline
        );
        let err = parse_args(&args(&["Customer", "--inline"])).unwrap_err();
        assert!(err.contains("goes with `--view` or `--generate`"), "{err}");
        let o = parse_args(&args(&[
            "Invoice",
            "--generate",
            "number:string",
            "--backend",
            "/api/invoices",
            "--presence",
        ]))
        .unwrap();
        assert!(o.presence && o.view);
        let hint = presence_hint("invoices");
        assert!(hint.contains(".presence([\"invoices.*\"])"), "{hint}");
        assert!(hint.contains("Broadcast::channel('invoices.{id}', fn ($user, $id) => ['id' => $user->id, 'name' => $user->name]);"), "{hint}");
        assert_eq!(
            parse_args(&args(&["Customer", "--generate", "name:string"]))
                .map(|o| (o.generate, o.view, o.fields))
                .unwrap(),
            (true, true, vec!["name:string".to_string()])
        );
        assert!(parse_args(&args(&["Customer", "name:string"]))
            .unwrap_err()
            .contains("fields go with `--generate`"));
        assert!(parse_args(&args(&[])).unwrap_err().contains("usage"));
    }

    #[test]
    fn backend_takes_a_path_and_goes_with_generate() {
        let args = |a: &[&str]| parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let opts = args(&[
            "Invoice",
            "--backend",
            "/api/invoices/",
            "--generate",
            "number:string",
        ])
        .unwrap();
        assert_eq!(opts.backend.as_deref(), Some("/api/invoices"));
        assert!(opts.generate);
        assert!(args(&["Invoice", "--backend", "/api/invoices"])
            .unwrap_err()
            .contains("--generate"));
        assert!(args(&["Invoice", "--backend"])
            .unwrap_err()
            .contains("API path"));
        assert!(args(&[
            "Invoice",
            "--backend",
            "api/invoices",
            "--generate",
            "a:string"
        ])
        .is_err());
        assert!(args(&[
            "Invoice",
            "--backend",
            "/api/x?y=1",
            "--generate",
            "a:string"
        ])
        .is_err());
    }

    #[test]
    fn a_file_field_goes_up_with_the_form_and_downloads() {
        let specs: Vec<String> = ["number:string", "pdf:file?"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let model =
            generate::model_from_fields("Invoice", &specs, Path::new("/nowhere/src")).unwrap();
        let files = render(&model, true, Some("/api/invoices"));
        let text = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let commands = text("commands.rs");
        for needle in [
            "use elyra::files::ChosenFile;",
            "input: InvoiceInput, pdf: Option<ChosenFile>)",
            "with_files(ctx.get::<Backend>().post(PATH), &input, &[(\"pdf\", &pdf)]",
            "fn with_files(",
            "request.fields(input)",
            "pub async fn invoices_pdf(ctx: Ctx, id: i64, to: ChosenFile) -> Result<String>",
            ".download_to(&to)",
        ] {
            assert!(
                compact(commands).contains(&compact(needle)),
                "missing {needle:?} in:\n{commands}"
            );
        }
        let input = commands
            .split("pub struct InvoiceInput {")
            .nth(1)
            .unwrap()
            .split('}')
            .next()
            .unwrap();
        assert!(!input.contains("pdf"), "the file isn't JSON input: {input}");
        assert!(text("model.rs").contains("pub pdf: Option<String>,"));
        assert!(text("mod.rs").contains("invoices_pdf,"));
        let tests = text("tests.rs");
        assert!(tests.contains("a_file_goes_with_the_form_and_downloads_where_the_user_chose"));
        assert!(tests.contains("(input(1), None::<ChosenFile>,)"));
        // Without a file field, nothing changes.
        let plain = render(&customer(), true, Some("/api/customers"));
        assert!(!plain[1].1.contains("ChosenFile"));
        // The views open the file dialogs: the `system` feature.
        let manifest = "[dependencies]\nelyra = { path = \"x\", features = [\"database\", \"backend\"] }\nserde_json = \"1\"\n[dev-dependencies]\ntokio = { version = \"1\", features = [\"macros\"] }\n";
        assert!(missing_dependencies(manifest, true, true)
            .iter()
            .any(|m| m.contains("\"system\"")));
        assert!(missing_dependencies(manifest, true, false).is_empty());
    }

    /// `s` without whitespace, to compare generated code however it's wrapped.
    fn compact(s: &str) -> String {
        s.split_whitespace().collect()
    }

    #[test]
    fn a_backend_resource_has_a_model_and_no_migration() {
        let model = customer();
        let files = render(&model, true, Some("/api/customers"));
        let names: Vec<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(names, ["mod.rs", "commands.rs", "tests.rs", "model.rs"]);
        let text = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        assert!(
            text("mod.rs").contains("mod model;") && !text("mod.rs").contains("mod migration;")
        );
        assert!(text("commands.rs").contains("pub(super) const PATH: &str = \"/api/customers\";"));
        assert!(text("commands.rs").contains("ctx.get::<Backend>()"));
        assert!(!text("commands.rs").contains("Database"), "no local table");
        // Its commands link to its pages too (RFC 0013).
        for needle in [
            "#[command(live, can = \"customers.view\", link = \"/customers/{id}\")]\npub async fn customers_show",
            "#[command(can = \"customers.create\", link = \"/customers/{result.id}\")]\npub async fn customers_store",
            "#[command(can = \"customers.delete\")]\npub async fn customers_destroy",
        ] {
            assert!(text("commands.rs").contains(needle), "missing {needle:?}");
        }
        // It works offline (RFC 0007): the writes wait, and their events come
        // once they're sent.
        assert_eq!(text("commands.rs").matches(".queue_offline()").count(), 3);
        // An update and a delete show at once (RFC 0039); a create waits for
        // the server.
        assert!(text("commands.rs").contains(".optimistic_with(&input)\n        .queue_offline()"));
        assert_eq!(text("commands.rs").matches(".optimistic()").count(), 1);
        assert!(text("commands.rs").contains("pub(super) async fn outbox_sent("));
        assert!(text("mod.rs").contains("pub async fn outbox_sent("));
        assert!(text("tests.rs").contains("saved_offline_is_sent_once_back"));
        // It follows its channel (RFC 0006); a local resource has none.
        assert!(text("mod.rs")
            .contains("pub const FOLLOWS: &[(&str, &str)] = &[(\"customers\", commands::PATH)];"));
        assert!(!render_mod(&model, &super::names("Customer"), true, None).contains("FOLLOWS"));
        assert!(
            render(&model, true, Some("/api/v2/crm/accounts"))[0]
                .1
                .contains("&[(\"accounts\", commands::PATH)]"),
            "the channel is the route, not the model"
        );
        assert!(
            text("model.rs").contains("pub created_at: Option<String>"),
            "Laravel's ISO dates"
        );
        assert!(
            text("model.rs").contains("pub can: Option<std::collections::BTreeMap<String, bool>>"),
            "a record's own abilities reach the views"
        );
        assert!(missing_dependencies("[dependencies]\nelyra = { path = \"x\", features = [\"database\"] }\nserde_json = \"1\"\n[dev-dependencies]\ntokio = { version = \"1\", features = [\"macros\"] }\n", true, false)
            .iter()
            .any(|m| m.contains("backend")));
    }
}
