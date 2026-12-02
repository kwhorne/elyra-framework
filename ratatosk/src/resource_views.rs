//! `rata make:resource <Model> --view` — the Svelte half of a resource (RFC
//! 0001 step 4): a list, a form for create and edit, and a detail view, over the
//! typed `api.*` that codegen emits for the resource's commands.
//!
//! The views use only what ships — the scaffold's CSS variables and `.btn` /
//! `.card`, the runtime's router, `confirm`, `toast` and `validationErrors` — so
//! they match the theme and need no new dependency. Labels go through `$t` when
//! the project has `lang/en.json`, whose English defaults this merges in.

use std::path::{Component, Path, PathBuf};

use crate::make_resource::{Field, Filter, Format, Kind, ModelInfo, Names, ParentView};

/// A reference whose parent has its own resource: the form picks it in a
/// Combobox, the detail view links to it.
fn parent(f: &Field) -> Option<(&ParentView, &str)> {
    let r = f.references.as_ref()?;
    Some((r.view.as_ref()?, r.pk.as_str()))
}

/// A field the views show by a name they find: a parent with its own
/// resource, or a person (RFC 0096).
fn named(f: &Field) -> bool {
    parent(f).is_some() || f.is_person() || f.is_team()
}

/// Rows per page the list asks for.
const PER_PAGE: i64 = 25;
/// Columns the list shows; the detail view shows every field.
const MAX_COLUMNS: usize = 5;

/// A label key and its English default.
pub(crate) type Label = (String, String);

/// A label, either translated (`$t("customers.save")`) or plain English. The
/// keys used are collected so the English defaults can be merged into the
/// project's `lang/en.json`.
pub(crate) struct Labels {
    ns: String,
    i18n: bool,
    used: Vec<(String, String)>,
}

impl Labels {
    pub(crate) fn new(ns: &str, i18n: bool) -> Self {
        Labels {
            ns: ns.to_string(),
            i18n,
            used: Vec::new(),
        }
    }

    fn remember(&mut self, key: &str, en: &str) {
        if !self.used.iter().any(|(k, _)| k == key) {
            self.used.push((key.to_string(), en.to_string()));
        }
    }

    /// In markup: `{$t("ns.key")}` or the text.
    fn m(&mut self, key: &str, en: &str) -> String {
        self.remember(key, en);
        if self.i18n {
            format!("{{$t(\"{}.{key}\")}}", self.ns)
        } else {
            en.to_string()
        }
    }

    /// In script: `$t("ns.key")` or a string literal.
    fn js(&mut self, key: &str, en: &str) -> String {
        self.remember(key, en);
        if self.i18n {
            format!("$t(\"{}.{key}\")", self.ns)
        } else {
            js_str(en)
        }
    }

    /// In markup, with `:name` placeholders filled from JS expressions.
    fn mp(&mut self, key: &str, en: &str, params: &[(&str, &str)]) -> String {
        self.remember(key, en);
        if self.i18n {
            let args: Vec<String> = params.iter().map(|(n, e)| format!("{n}: {e}")).collect();
            format!("{{$t(\"{}.{key}\", {{ {} }})}}", self.ns, args.join(", "))
        } else {
            // Longest name first, so `:to` doesn't eat the start of `:total`.
            let mut ordered = params.to_vec();
            ordered.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
            let mut out = en.to_string();
            for (name, expr) in ordered {
                out = out.replace(&format!(":{name}"), &format!("{{{expr}}}"));
            }
            out
        }
    }

    /// In script, a function of one value filling `:param`:
    /// `(v) => $t("ns.key", { param: v })`, or a template literal.
    fn js_fn(&mut self, key: &str, en: &str, param: &str) -> String {
        self.remember(key, en);
        if self.i18n {
            format!("(v) => $t(\"{}.{key}\", {{ {param}: v }})", self.ns)
        } else {
            let template = en
                .replace('\\', "\\\\")
                .replace('`', "\\`")
                .replace(&format!(":{param}"), "${v}");
            format!("(v) => `{template}`")
        }
    }

    /// The `import` for `t`, when labels are translated.
    fn import(&self) -> &'static str {
        if self.i18n {
            ", t"
        } else {
            ""
        }
    }

    pub(crate) fn used(&self) -> &[(String, String)] {
        &self.used
    }
}

fn js_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `credit_limit` -> `Credit limit`.
pub(crate) fn humanize(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn field_label(l: &mut Labels, f: &Field) -> String {
    l.m(&format!("fields.{}", f.name), &humanize(&f.name))
}

/// How a value reads in the list and the detail view.
fn display(f: &Field, var: &str, l: &mut Labels) -> String {
    let v = format!("{var}.{}", f.name);
    // Due by (RFC 0106): *Due tomorrow*, *2 days overdue*.
    if f.due {
        return format!("<DueBadge due={{{v}}} />");
    }
    // A record's stage (RFC 0107): *New*, *In progress*, *Solved*.
    if f.is_stage() {
        return format!("<StageBadge stage={{{v}}} />");
    }
    if f.is_file() {
        return format!("{{{v} ?? \"—\"}}");
    }
    match f.kind {
        Kind::Bool => {
            let yes = l.js("yes", "Yes");
            let no = l.js("no", "No");
            if f.nullable {
                format!("{{{v} == null ? \"—\" : {v} ? {yes} : {no}}}")
            } else {
                format!("{{{v} ? {yes} : {no}}}")
            }
        }
        Kind::Other => format!("<code>{{JSON.stringify({v})}}</code>"),
        _ if f.nullable => format!("{{{v} ?? \"—\"}}"),
        _ => format!("{{{v}}}"),
    }
}

/// A label as a JavaScript expression inside `{…}`: `$t(…)` as it is, a
/// plain label quoted.
fn js_label(label: &str) -> String {
    if label.starts_with("{") && label.ends_with("}") {
        label[1..label.len() - 1].to_owned()
    } else {
        js_str(label)
    }
}

/// `import … from "<this>"`: the generated bindings, relative to the views.
/// Both paths are relative to the project root.
pub(crate) fn bindings_import(view_dir: &Path, bindings: &Path) -> String {
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    };
    let from = parts(view_dir);
    let mut to = parts(&bindings.with_extension(""));
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut rel: Vec<String> = vec!["..".to_string(); from.len() - common];
    if rel.is_empty() {
        rel.push(".".into());
    }
    rel.extend(to.drain(common..));
    rel.join("/")
}

fn header(what: &str, n: &Names) -> String {
    format!(
        "<!--\n  {what} — generated by `rata make:resource {} --view`, and yours to change.\n-->\n",
        n.ty
    )
}

/// The field a record is called by: its first text field that's always
/// there, as the detail view's title.
fn title_field(m: &ModelInfo) -> Option<&Field> {
    m.editable
        .iter()
        .find(|f| f.kind == Kind::Text && !f.nullable && !f.is_file() && !f.is_stage())
}

pub(crate) fn render_index_js(m: &ModelInfo, n: &Names, bindings: &str, gate: bool) -> String {
    let p = &n.plural;
    let route = format!("/{p}");
    // The ⌘K palette finds a record by what the list searches, when it has
    // a name to show it by.
    let (imports, search) = match title_field(m) {
        None => (String::new(), String::new()),
        Some(f) => {
            let can = if gate {
                format!("\n  can: \"{p}.view\",")
            } else {
                String::new()
            };
            (
                format!(
                    "import {{ navigate }} from \"@elyra/runtime\";\nimport {{ api }} from \"{bindings}\";\n\n"
                ),
                format!(
                    r#"
/** The ⌘K palette finds {plural_human} by name, as the list searches. */
export const search = {{
  id: "{p}",
  title: "{title}",{can}
  search: async (query) => {{
    const page = await api.{p}_index({{ search: query, per_page: 5 }});
    return (Array.isArray(page) ? page : (page?.data ?? [])).map((r) => ({{
      title: String(r.{name}),
      subtitle: "{human_cap}",
      action: () => navigate(`/{p}/${{r.{pk}}}`),
    }}));
  }},
}};
"#,
                    plural_human = humanize(p).to_lowercase(),
                    title = humanize(p),
                    name = f.name,
                    human_cap = humanize(&n.human),
                    pk = m.pk,
                ),
            )
        }
    };
    format!(
        r#"// The {human} pages — generated by `rata make:resource {ty} --view`, and
// yours to change. rata lists this folder in ../index.js.

{imports}export const routes = {{
  "{route}": () => import("./Index.svelte"),
{board_route}  "{route}/new": () => import("./Form.svelte"),
  "{route}/:id": () => import("./Show.svelte"),
  "{route}/:id/edit": () => import("./Form.svelte"),
}};

export const nav = [{{ label: "{title}", path: "{route}" }}];
{search}"#,
        human = n.human,
        ty = n.ty,
        title = humanize(&n.plural),
        // The board (RFC 0108): the list by its stages, its own route.
        board_route = if m.board && m.editable.iter().any(|f| f.is_stage()) {
            format!("  \"{route}/board\": () => import(\"./Index.svelte\"),\n  \"{route}/board/times\": () => import(\"./Index.svelte\"),\n")
        } else {
            String::new()
        },
    )
}

pub(crate) fn render_index(
    m: &ModelInfo,
    n: &Names,
    bindings: &str,
    l: &mut Labels,
    backend: Option<&str>,
    gate: bool,
    inline: bool,
) -> String {
    let p = &n.plural;
    let pk = &m.pk;
    let human = &n.human;
    // Assigned to me (RFC 0096): the first person field, over the backend.
    let mine = backend.and(
        m.editable
            .iter()
            .find(|f| f.is_person() && f.filter().is_some()),
    );
    // Waiting for me (RFC 0098): the list by its approvals, over the backend.
    let approval = backend.is_some() && m.approval;
    // Due by (RFC 0106): *Overdue*, the list by its due field, over the backend.
    let due = backend.and(m.editable.iter().find(|f| f.due));
    // The board (RFC 0108): over the backend, by the stage field.
    let board_on = backend.is_some() && m.board && m.editable.iter().any(|f| f.is_stage());
    let mut shown: Vec<&Field> = m
        .editable
        .iter()
        .filter(|f| f.kind != Kind::Other)
        .take(MAX_COLUMNS)
        .collect();
    // A due date and a stage are the list's, past the first columns too:
    // in the last ones (RFC 0106, 0107).
    let kept = |f: &Field| f.due || f.is_stage();
    for f in m.editable.iter().filter(|f| kept(f)) {
        if !shown.iter().any(|s| s.name == f.name) {
            if let Some(at) = shown.iter().rposition(|s| !kept(s)) {
                shown.remove(at);
            }
            shown.push(f);
        }
    }

    let confirm_delete = l.js("confirm_delete", &format!("Delete this {human}?"));
    let delete_js = l.js("delete", "Delete");
    let deleted = l.js("deleted", &format!("{} deleted", humanize(human)));
    let title = l.m("title", &humanize(p));
    let title_js = l.js("title", &humanize(p));
    let search_ph = l.js("search", "Search…");
    let new_label = l.m("new", &format!("New {human}"));
    let failed = l.js(
        "failed",
        &format!("The {} couldn't be loaded", p.replace('_', " ")),
    );
    let no_match = l.js(
        "no_match",
        &format!("No {} match your search.", n.plural.replace('_', " ")),
    );
    let empty = l.js("empty", &format!("No {} yet.", n.plural.replace('_', " ")));
    let delete_m = l.m("delete", "Delete");
    let total = l.js_fn("total", ":total in all", "total");
    let previous = l.js("previous", "Previous");
    let next = l.js("next", "Next");
    let page_label = l.js_fn("page", "Page :page", "page");
    let resize = l.js_fn("resize", "Resize :column", "column");
    let offline = offline_index(l, n, backend);

    // The command takes `filters` when a field has one (RFC 0069).
    let filters_init = if approval || m.editable.iter().any(|f| f.filter().is_some()) {
        "filters: null, "
    } else {
        ""
    };
    // The columns are the table's: a column sorts by itself, as the command
    // allows; a cell shows the field.
    let columns: String = if shown.is_empty() {
        format!("    {{ key: \"{pk}\", label: \"#\", pin: true }},\n")
    } else {
        shown
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let label = l.js(&format!("fields.{}", f.name), &humanize(&f.name));
                // Its filter, as the command takes it (RFC 0069).
                let filter = match f.filter() {
                    Some(Filter::Text) => ", filter: \"text\"".to_string(),
                    Some(Filter::Dates) => ", filter: \"dates\"".to_string(),
                    Some(Filter::Range) => ", filter: \"range\"".to_string(),
                    // By the parent's `ref` (RFC 0083).
                    Some(Filter::Keys) => ", filter: \"ref\"".to_string(),
                    Some(Filter::Flag) => format!(
                        ", filter: {{ options: [[true, {}], [false, {}]] }}",
                        l.js("yes", "Yes"),
                        l.js("no", "No")
                    ),
                    // Due by (RFC 0106): as the server answers it, by its clock.
                    Some(Filter::Due) => format!(
                        ", filter: {{ options: [[\"overdue\", {}], [\"today\", {}], [\"week\", {}], [\"none\", {}]] }}",
                        l.js("due_overdue", "Overdue"),
                        l.js("due_today", "Due today"),
                        l.js("due_week", "Due this week"),
                        l.js("due_none", "No due date")
                    ),
                    // A record's stage (RFC 0107): open, closed, or one of them.
                    Some(Filter::Stage) => {
                        let mut options = vec![
                            format!("[\"_open\", {}]", l.js("stage_open", "Open")),
                            format!("[\"_closed\", {}]", l.js("stage_closed", "Closed")),
                        ];
                        for key in &f.stages {
                            options.push(format!(
                                "[\"{key}\", {}]",
                                l.js(&format!("stages.{key}"), &humanize(key))
                            ));
                        }
                        format!(", filter: {{ options: [{}] }}", options.join(", "))
                    }
                    None => String::new(),
                };
                // A column the list filters by is one the user may group by (RFC 0074).
                let filter = if filter.is_empty() {
                    filter
                } else {
                    format!("{filter}, groupable: true")
                };
                // The first, the record's link, is pinned while a wide list scrolls (RFC 0075).
                let pin = if i == 0 { ", pin: true" } else { "" };
                // `--inline`: the rest are edited where they are (RFC 0078);
                // the first opens the record. A column named other than its
                // field isn't, as the row and the input disagree on its key.
                // A parent with its own resource: shown by its name, and
                // picked by searching its list (RFC 0082).
                let reference = match parent(f) {
                    Some((view, ppk)) => format!(
                        ", ref: {{ search: (search) => api.{0}_index({{ search, per_page: 20 }}), find: (id) => api.{0}_show(id), value: \"{ppk}\", label: \"{1}\" }}",
                        view.plural, view.label
                    ),
                    // A person: the people the server lets the user see (RFC 0096).
                    None if f.is_person() => format!(
                        ", ref: {{ search: (search) => api.{p}_people(search), find: (id) => api.{p}_person(id), value: \"id\", label: \"name\" }}"
                    ),
                    // A team: the teams the server lets the user see (RFC 0102).
                    None if f.is_team() => format!(
                        ", ref: {{ search: (search) => api.{p}_teams(search), find: (id) => api.{p}_team(id), value: \"id\", label: \"name\" }}"
                    ),
                    None => String::new(),
                };
                let kind = if named(f) {
                    Some("ref")
                } else {
                    f.edit()
                };
                // The first is typed in a new row's cell (RFC 0081).
                let edit = match kind {
                    Some(kind) if inline && i > 0 && f.column == f.name => {
                        format!(", edit: \"{kind}\"")
                    }
                    Some(kind) if inline && i == 0 && f.column == f.name => {
                        format!(", create: \"{kind}\"")
                    }
                    _ => String::new(),
                };
                format!(
                    "    {{ key: \"{}\", label: {label}{pin}{filter}{reference}{edit} }},\n",
                    f.column
                )
            })
            .collect()
    };
    // Each row's approval (RFC 0098): its badge, and the filter the server
    // answers by the approvals; not sorted, as the server doesn't.
    let columns = if approval {
        let options = [
            ("mine", "waiting_for_me", "Waiting for me"),
            ("waiting", "approval_waiting", "Waiting"),
            ("approved", "approval_approved", "Approved"),
            ("declined", "approval_declined", "Declined"),
            ("none", "approval_none", "Not sent for approval"),
        ]
        .iter()
        .map(|(value, key, en)| format!("[\"{value}\", {}]", l.js(key, en)))
        .collect::<Vec<_>>()
        .join(", ");
        format!(
            "{columns}    {{ key: \"approval\", label: {}, sortable: false, filter: {{ options: [{options}] }} }},\n",
            l.js("approval", "Approval")
        )
    } else {
        columns
    };
    let link = |value: &str| format!("<a href={{href(`/{p}/${{row.{pk}}}`)}}>{value}</a>");
    let cells: String = if shown.is_empty() {
        format!("      {}\n", link(&format!("#{{row.{pk}}}")))
    } else {
        let mut out = String::new();
        for (i, f) in shown.iter().enumerate() {
            // A parent's or a person's name, as the table found it (RFC 0082).
            let value = if named(f) {
                "{text}".to_string()
            } else {
                display(f, "row", l)
            };
            let value = if i == 0 { link(&value) } else { value };
            let keyword = if i == 0 { "#if" } else { ":else if" };
            out.push_str(&format!(
                "      {{{keyword} col.key === \"{}\"}}{value}\n",
                f.column
            ));
        }
        out.push_str("      {/if}\n");
        out
    };
    // The approval's cell: the row's, beside the page.
    let cells = if approval {
        let badge =
            format!("<ApprovalBadge approval={{$list.value?.approvals?.[row.{pk}] ?? null}} />");
        match cells.strip_suffix("      {/if}\n") {
            Some(rest) => {
                format!("{rest}      {{:else if col.key === \"approval\"}}{badge}\n      {{/if}}\n")
            }
            None => format!(
                "      {{#if col.key === \"approval\"}}{badge}\n      {{:else}}{}      {{/if}}\n",
                cells.trim_start()
            ),
        }
    } else {
        cells
    };

    format!(
        r#"{header}<script>
  import {{ untrack }} from "svelte";
  import {{ {mine_import}{can_import}{offline_imports}href, navigate, {offline_outbox}route, toast{t} }} from "@elyra/runtime";
  import {{ {approval_import}{board_import}Button, {offline_ui}{due_import}Empty, {board_input}{stage_import}{times_import}Table }} from "@elyra/ui";
  import {{ api, live }} from "{bindings}";

  // What the list asks for: the Table writes the search, the sort and the
  // page here, and the list runs again. It's live too: Rust re-runs it when
  // a write — in this window or any other — changes what it shows.
  let query = $state({{ search: null, {filters_init}sort: "{pk}", direction: "asc", page: 1, per_page: {PER_PAGE} }});
  const list = $derived(live.{p}_index(query));

  // The list's view is in its route (RFC 0070): `/{p}?view=Mine` opens it in
  // the user's view "Mine", and picking one puts it there, so it's a link.
  let view = $state(null);
  $effect(() => {{
    const wanted = $route.query?.view ?? null;
    untrack(() => {{
      if (wanted !== view) view = wanted;
    }});
  }});
  $effect(() => {{
    const now = view;
    untrack(() => {{
      if (($route.query?.view ?? null) !== now) navigate("/{p}", {{ replace: true, query: now ? {{ view: now }} : {{}} }});
    }});
  }});

  const columns = $derived([
{columns}  ]);

  async function remove(row) {{
    try {{
      await api.{p}_destroy(row.{pk});
      toast({deleted}, {{ variant: "success" }});
    }} catch (e) {{
{remove_catch}    }}
  }}

  const message = (e) => e?.detail ?? e?.message ?? String(e);
{inline_script}{offline_script}{mine_script}{overdue_script}{waiting_script}{board_script}</script>

<div class="resource">
  <div class="head">
    <h2>{title}</h2>
{mine_button}{overdue_button}{waiting_button}{board_toggle}    <Button variant="primary" href="/{p}/new"{can_create}>{new_label}</Button>
  </div>
{offline_markup}
{board_open}  <Table
    page={{list}}
    bind:query
    every={{(q) => api.{p}_index(q)}}
    {{columns}}
    sortable
    search
    resizable
    choosable
    views={{[]}}
    bind:view
    persist="{p}"
    label={{{title_js}}}
    onrowclick={{(row) => navigate(`/{p}/${{row.{pk}}}`)}}
    preview={{(row) => `/{p}/${{row.{pk}}}`}}
{inline_props}{approval_select}    labels={{{{ search: {search_ph}, failed: {failed}, total: {total}, previous: {previous}, next: {next}, page: {page_label}, resize: {resize} }}}}
  >
    {{#snippet cell({cell_params})}}
{cells}    {{/snippet}}
    {{#snippet empty()}}
      <Empty title={{query.search ? {no_match} : {empty}}} />
    {{/snippet}}
{approval_bulk}    {{#snippet actions(row)}}
      {row_delete_open}<Button size="sm" variant="danger" confirm={{{confirm_delete}}} confirmLabel={{{delete_js}}} onclick={{() => remove(row)}}>{delete_m}</Button>{row_delete_close}
    {{/snippet}}
  </Table>
{board_close}</div>

<style>
  .resource {{ max-width: 960px; display: grid; gap: 14px; }}
  .head {{ display: flex; align-items: center; gap: 12px; }}
  .head h2 {{ flex: 1; margin: 0; font-size: 18px; font-weight: 600; }}
  a {{ color: var(--elyra-accent); text-decoration: none; }}
  a:hover {{ text-decoration: underline; }}
{offline_css}</style>
"#,
        header = header("The list", n),
        t = l.import(),
        // What the user may do, by Laravel (RFC 0010): what they can't is hidden.
        can_import = if gate { "can, " } else { "" },
        can_create = if gate {
            format!(" can=\"{p}.create\"")
        } else {
            String::new()
        },
        row_delete_open = if gate {
            format!("{{#if row.can?.delete ?? $can(\"{p}.delete\")}}")
        } else {
            String::new()
        },
        row_delete_close = if gate { "{/if}" } else { "" },
        offline_imports = if backend.is_some() {
            "connection, "
        } else {
            ""
        },
        offline_outbox = if backend.is_some() { "outbox, " } else { "" },
        offline_ui = if backend.is_some() { "Callout, " } else { "" },
        offline_script = offline.script,
        offline_markup = offline.markup,
        offline_css = offline.css,
        mine_import = if mine.is_some() { "auth, " } else { "" },
        mine_script = match mine {
            Some(f) => format!(
                "\n  // Assigned to me (RFC 0096): the list filtered by its {0}, the user's own.\n  \
                 const mine = $derived(\n    Array.isArray(query.filters?.{0}) &&\n      query.filters.{0}.length === 1 &&\n      String(query.filters.{0}[0]) === String($auth.user?.id),\n  );\n  \
                 function toggleMine() {{\n    const filters = {{ ...(query.filters ?? {{}}) }};\n    if (mine) delete filters.{0};\n    else filters.{0} = [String($auth.user?.id)];\n    \
                 query = {{ ...query, filters: Object.keys(filters).length ? filters : null, page: 1 }};\n  }}\n",
                f.column
            ),
            None => String::new(),
        },
        mine_button = match mine {
            Some(_) => format!(
                "    <Button variant={{mine ? \"default\" : \"ghost\"}} aria-pressed={{mine}} onclick={{toggleMine}}>{}</Button>\n",
                l.m("assigned_to_me", "Assigned to me")
            ),
            None => String::new(),
        },
        approval_import = if approval { "ApprovalBadge, ApproveMany, " } else { "" },
        board_import = if board_on { "Board, " } else { "" },
        board_input = if board_on { "Input, " } else { "" },
        board_script = if board_on {
            format!(
                "\n  // The board (RFC 0108): the list by its stages at `/{p}/board`, by the\n  \
                 // same search and filters; a card moved by the stage's rules.\n  \
                 const boardMode = $derived(($route.path ?? \"\").endsWith(\"/board\"));\n  \
                 const board = $derived(boardMode ? live.{p}_board(query, null, null) : null);\n  \
                 // Its times in stage (RFC 0110) at `/{p}/board/times`, by a period.\n  \
                 const timesMode = $derived(($route.path ?? \"\").endsWith(\"/board/times\"));\n  \
                 let period = $state(\"30\");\n  \
                 const periodFrom = (p) =>\n    \
                 p === \"year\" ? Math.floor(new Date(new Date().getFullYear(), 0, 1).getTime() / 1000) : Math.floor(Date.now() / 1000) - Number(p) * 86_400;\n  \
                 const times = $derived(timesMode ? live.{p}_stage_times(query, periodFrom(period), null) : null);\n"
            )
        } else {
            String::new()
        },
        board_toggle = if board_on {
            format!(
                "    <Button variant={{boardMode || timesMode ? \"ghost\" : \"default\"}} aria-pressed={{!boardMode && !timesMode}} href=\"/{p}\">{}</Button>\n    \
                 <Button variant={{boardMode ? \"default\" : \"ghost\"}} aria-pressed={{boardMode}} href=\"/{p}/board\">{}</Button>\n    \
                 <Button variant={{timesMode ? \"default\" : \"ghost\"}} aria-pressed={{timesMode}} href=\"/{p}/board/times\">{}</Button>\n",
                l.m("list", "List"),
                l.m("board", "Board"),
                l.m("times", "Times")
            )
        } else {
            String::new()
        },
        board_open = if board_on {
            let title = match title_field(m) {
                Some(f) => format!("(r) => r.{}", f.name),
                None => format!("(r) => `#${{r.{pk}}}`"),
            };
            let due = match m.editable.iter().find(|f| f.due) {
                Some(f) => format!(" due={{(r) => r.{}}}", f.name),
                None => String::new(),
            };
            format!(
                "{{#if boardMode}}\n  \
                 <Input type=\"search\" placeholder={{{search}}} bind:value={{() => query.search ?? \"\", (v) => (query = {{ ...query, search: v || null, page: 1 }})}} />\n  \
                 <Board\n    board={{$board?.value ?? null}}\n    title={{{title}}}{due}\n    \
                 onopen={{(r) => navigate(`/{p}/${{r.{pk}}}`)}}\n    \
                 onmove={{(r, to) => api.{p}_move(r.{pk}, to)}}\n    \
                 onmore={{(key, page) => api.{p}_board(query, key, page)}}\n  />\n\
                 {{:else if timesMode}}\n  \
                 <div role=\"group\" aria-label={{{period_label}}}>\n    \
                 <Button size=\"sm\" variant={{period === \"30\" ? \"default\" : \"ghost\"}} aria-pressed={{period === \"30\"}} onclick={{() => (period = \"30\")}}>{d30}</Button>\n    \
                 <Button size=\"sm\" variant={{period === \"90\" ? \"default\" : \"ghost\"}} aria-pressed={{period === \"90\"}} onclick={{() => (period = \"90\")}}>{d90}</Button>\n    \
                 <Button size=\"sm\" variant={{period === \"year\" ? \"default\" : \"ghost\"}} aria-pressed={{period === \"year\"}} onclick={{() => (period = \"year\")}}>{year}</Button>\n  \
                 </div>\n  \
                 <StageTimes times={{$times?.value ?? null}} />\n\
                 {{:else}}\n",
                search = l.js("search", "Search…"),
                period_label = l.js("period", "Period"),
                d30 = l.m("last_30_days", "30 days"),
                d90 = l.m("last_90_days", "90 days"),
                year = l.m("this_year", "This year"),
            )
        } else {
            String::new()
        },
        board_close = if board_on { "{/if}\n" } else { "" },
        times_import = if board_on { "StageTimes, " } else { "" },
        due_import = if shown.iter().any(|f| f.due) { "DueBadge, " } else { "" },
        stage_import = if shown.iter().any(|f| f.is_stage()) { "StageBadge, " } else { "" },
        overdue_script = match due {
            Some(f) => format!(
                "\n  // Overdue (RFC 0106): the list filtered by its {0}, past it.\n  \
                 const overdue = $derived(\n    Array.isArray(query.filters?.{0}) &&\n      query.filters.{0}.length === 1 &&\n      query.filters.{0}[0] === \"overdue\",\n  );\n  \
                 function toggleOverdue() {{\n    const filters = {{ ...(query.filters ?? {{}}) }};\n    if (overdue) delete filters.{0};\n    else filters.{0} = [\"overdue\"];\n    \
                 query = {{ ...query, filters: Object.keys(filters).length ? filters : null, page: 1 }};\n  }}\n",
                f.column
            ),
            None => String::new(),
        },
        overdue_button = match due {
            Some(_) => format!(
                "    <Button variant={{overdue ? \"default\" : \"ghost\"}} aria-pressed={{overdue}} onclick={{toggleOverdue}}>{}</Button>\n",
                l.m("overdue", "Overdue")
            ),
            None => String::new(),
        },
        // Many approved or declined at once, the selected (RFC 0100).
        approval_select = if approval { "    select\n" } else { "" },
        approval_bulk = if approval {
            format!(
                "    {{#snippet bulk(ids, clear)}}\n      <ApproveMany {{ids}} onapprove={{(ids) => api.{p}_approve_many(ids)}} ondecline={{(ids, reason) => api.{p}_decline_many(ids, reason)}} {{clear}} />\n    {{/snippet}}\n"
            )
        } else {
            String::new()
        },
        waiting_script = if approval {
            "\n  // Waiting for me (RFC 0098): the list filtered by its approvals, waiting for the user.\n  \
             const waitingForMe = $derived(\n    Array.isArray(query.filters?.approval) &&\n      query.filters.approval.length === 1 &&\n      query.filters.approval[0] === \"mine\",\n  );\n  \
             function toggleWaitingForMe() {\n    const filters = { ...(query.filters ?? {}) };\n    if (waitingForMe) delete filters.approval;\n    else filters.approval = [\"mine\"];\n    \
             query = { ...query, filters: Object.keys(filters).length ? filters : null, page: 1 };\n  }\n"
                .to_string()
        } else {
            String::new()
        },
        waiting_button = if approval {
            format!(
                "    <Button variant={{waitingForMe ? \"default\" : \"ghost\"}} aria-pressed={{waitingForMe}} onclick={{toggleWaitingForMe}}>{}</Button>\n",
                l.m("waiting_for_me", "Waiting for me")
            )
        } else {
            String::new()
        },
        cell_params = if shown.iter().any(|f| named(f)) {
            "row, col, text"
        } else {
            "row, col"
        },
        remove_catch = offline.remove_catch,
        inline_script = if inline { inline_script(m, n, backend.is_some()) } else { String::new() },
        inline_props = match (inline, gate) {
            (false, _) => String::new(),
            (true, false) => {
                "    oneditrow={edit}\n    onsetmany={setMany}\n    oncreate={createRow}\n    ondelete={destroyRow}\n".to_string()
            }
            (true, true) => format!(
                "    oneditrow={{edit}}\n    onsetmany={{setMany}}\n    editable={{(row) => row.can?.update ?? $can(\"{p}.update\")}}\n    oncreate={{createRow}}\n    creatable={{$can(\"{p}.create\")}}\n    ondelete={{$can(\"{p}.delete\") ? destroyRow : undefined}}\n"
            ),
        },
    )
}

/// `--inline` (RFC 0078): a cell's change is the update command, with the
/// rest of the record's input as the row has it; a new row is the store
/// command (RFC 0081).
fn inline_script(m: &ModelInfo, n: &Names, backend: bool) -> String {
    let p = &n.plural;
    let pk = &m.pk;
    let input: String = m
        .editable
        .iter()
        .filter(|f| !f.is_file())
        .map(|f| format!("    {0}: row.{0},\n", f.name))
        .collect();
    // A file isn't changed from the list: none chosen.
    let files: String = m
        .editable
        .iter()
        .filter(|f| f.is_file())
        .map(|_| ", null")
        .collect();
    let call = format!("api.{p}_update(row.{pk}, {{ ...inputOf(row), ...values }}{files})");
    // A new row's input: the form's blank, as the command takes it.
    let blanks: String = m
        .editable
        .iter()
        .filter(|f| !f.is_file())
        .map(|f| {
            let v = match f.kind {
                Kind::Other => "null".to_string(),
                Kind::Text if f.nullable && f.default.is_none() => "null".to_string(),
                _ => blank(f),
            };
            format!("    {}: {v},\n", f.name)
        })
        .collect();
    let store = format!("api.{p}_store({{ ...blankInput(), ...values }}{files})");
    let create_body = if backend {
        // Offline, it waits in the outbox: no row yet to show or take back.
        format!(
            "    try {{\n      return await {store};\n    }} catch (e) {{\n      if (e?.kind !== \"queued\") throw e;\n    }}\n"
        )
    } else {
        format!("    return await {store};\n")
    };
    let body = if backend {
        // Offline, the write waits in the outbox: done, as far as the list goes.
        format!(
            "    try {{\n      await {call};\n    }} catch (e) {{\n      if (e?.kind !== \"queued\") throw e;\n    }}\n"
        )
    } else {
        format!("    await {call};\n")
    };
    format!(
        r#"
  // Editing in the table (RFC 0078): a row's changes are the update
  // command, once, with the rest of the input as the row has it (a block
  // pasted, RFC 0079). A field's 422 shows on its cell.
  const inputOf = (row) => ({{
{input}  }});
  async function edit(row, values) {{
{body}  }}
  // A column set for many selected rows: one command for them (RFC 0084).
  async function setMany(ids, values) {{
    return await api.{p}_update_many(ids, values);
  }}

  // A new row (RFC 0081): typed at the end of the list, or pasted as many,
  // made by the store command; ⌘Z takes it back through destroy.
  const blankInput = () => ({{
{blanks}  }});
  async function createRow(values) {{
{create_body}  }}
  // Not the list's own `remove`: no question, it's the user's undo.
  async function destroyRow(row) {{
    await api.{p}_destroy(row.{pk});
  }}
"#
    )
}

/// The list's part in working offline (RFC 0007) — empty for a local resource.
struct OfflineIndex {
    script: String,
    markup: String,
    css: &'static str,
    remove_catch: String,
}

fn offline_index(l: &mut Labels, n: &Names, backend: Option<&str>) -> OfflineIndex {
    let p = &n.plural;
    let Some(api) = backend else {
        return OfflineIndex {
            script: String::new(),
            markup: String::new(),
            css: "",
            remove_catch: "      toast(message(e), { variant: \"error\" });\n".into(),
        };
    };
    let deleted_offline = l.js(
        "deleted_offline",
        "Deleted — it will be sent when you're back online",
    );
    let banner = l.m(
        "offline",
        "Offline — this is what was last read. Changes are saved, and sent when you're back.",
    );
    let waiting = l.mp(
        "waiting",
        ":count change(s) waiting to be sent",
        &[("count", "waiting.length")],
    );
    let keep = l.m("keep_mine", "Keep mine");
    let take = l.m("take_theirs", "Take theirs");
    let fix = l.m("fix", "Fix");
    let discard = l.m("discard", "Discard");
    OfflineIndex {
        script: format!(
            r#"
  // Working offline (RFC 0007): this resource's writes that wait for the
  // network, and those the server refused — to fix, or to drop.
  const API = "{api}";
  const writes = $derived(
    $outbox.filter((w) => {{
      const path = w.path.split("?")[0];
      // Its own, not a record's comments: those wait on the record (RFC 0093).
      return path === API || (path.startsWith(`${{API}}/`) && !path.slice(API.length + 1).includes("/"));
    }}),
  );
  const waiting = $derived(writes.filter((w) => w.status === "pending"));
  const refused = $derived(writes.filter((w) => w.status === "failed"));

  // A refused create opens the empty form, an update the record's, with the
  // write's values and the server's errors.
  function fixPath(w) {{
    const id = w.path.split("?")[0].slice(API.length + 1);
    return id ? `/{p}/${{id}}/edit?write=${{w.id}}` : `/{p}/new?write=${{w.id}}`;
  }}
"#
        ),
        markup: format!(
            r#"
  {{#if $connection.state === "offline"}}
    <Callout>{banner}</Callout>
  {{/if}}
  {{#if waiting.length}}
    <p class="dim">{waiting}</p>
  {{/if}}
  {{#each refused as w (w.id)}}
    <Callout variant="danger">
      <div class="refused">
        <span>{{w.error}}</span>
        {{#if w.reason === "conflict"}}
          <Button size="sm" onclick={{() => outbox.keepMine(w.id)}}>{keep}</Button>
          <Button size="sm" onclick={{() => outbox.takeTheirs(w.id)}}>{take}</Button>
        {{:else if w.method !== "DELETE"}}
          <Button size="sm" href={{fixPath(w)}}>{fix}</Button>
        {{/if}}
        <Button size="sm" variant="ghost" onclick={{() => outbox.discard(w.id)}}>{discard}</Button>
      </div>
    </Callout>
  {{/each}}
"#
        ),
        css: "  .dim { margin: 0; color: var(--elyra-muted); }\n  .refused { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }\n  .refused span { flex: 1; }\n",
        remove_catch: format!(
            "      if (e?.kind === \"queued\") toast({deleted_offline}, {{ variant: \"info\" }});\n      else toast(message(e), {{ variant: \"error\" }});\n"
        ),
    }
}

/// The form's starting value for one field.
/// The field's `=default` when `--generate` gave one.
fn blank(f: &Field) -> String {
    // A new record's stage is the first (RFC 0107).
    if let Some(first) = f.stages.first() {
        return js_str(first);
    }
    match (f.kind, &f.default) {
        (Kind::Text, Some(d)) => js_str(d),
        (Kind::Int | Kind::Float | Kind::Bool, Some(d)) => d.clone(),
        (Kind::Text, None) => "\"\"".into(),
        (Kind::Int | Kind::Float, None) => "null".into(),
        (Kind::Bool, None) => "false".into(),
        (Kind::Other, _) => "\"null\"".into(),
    }
}

/// A textarea: JSON, and long text.
fn is_textarea(f: &Field) -> bool {
    f.kind == Kind::Other || f.format == Format::Long
}

pub(crate) fn render_form(
    m: &ModelInfo,
    n: &Names,
    bindings: &str,
    l: &mut Labels,
    backend: Option<&str>,
    presence: bool,
) -> String {
    let p = &n.plural;
    let pk = &m.pk;
    let human = &n.human;
    let has_json = m.editable.iter().any(|f| f.kind == Kind::Other);

    let blanks: String = m
        .editable
        .iter()
        .filter(|f| !f.is_file())
        .map(|f| format!("      {}: {},\n", f.name, blank(f)))
        .collect();
    let from_record: String = m
        .editable
        .iter()
        .filter(|f| !f.is_file())
        .map(|f| {
            let v = format!("record.{}", f.name);
            let value = match f.kind {
                Kind::Text if f.nullable => format!("{v} ?? \"\""),
                Kind::Bool if f.nullable => format!("{v} ?? false"),
                Kind::Other => format!("JSON.stringify({v} ?? null, null, 2)"),
                _ => v,
            };
            format!("      {}: {value},\n", f.name)
        })
        .collect();
    let payload: String = m
        .editable
        .iter()
        .filter(|f| !f.is_file())
        .map(|f| {
            let v = format!("form.{}", f.name);
            let value = match f.kind {
                Kind::Text if f.nullable => format!("{v} === \"\" ? null : {v}"),
                Kind::Int | Kind::Float => format!("number({v})"),
                Kind::Other => format!("json(\"{}\", {v})", f.name),
                _ => v,
            };
            format!("      {}: {value},\n", f.name)
        })
        .collect();

    let invalid_json = if has_json {
        l.js("invalid_json", "Not valid JSON.")
    } else {
        String::new()
    };
    let json_helper = if has_json {
        r#"
  // A JSON field is edited as text; bad JSON is a field error, not a request.
  let bad = [];
  function json(field, text) {
    try {
      return text.trim() === "" ? null : JSON.parse(text);
    } catch {
      bad.push(field);
      return null;
    }
  }
"#
        .to_string()
    } else {
        String::new()
    };
    let json_check = if has_json {
        format!(
            r#"    bad = [];
    const input = payload();
    if (bad.length) {{
      errors = Object.fromEntries(bad.map((field) => [field, [{invalid_json}]]));
      return;
    }}
"#
        )
    } else {
        "    const input = payload();\n".into()
    };

    // File fields (RFC 0009): the file the user chose goes beside the input.
    let file_fields: Vec<&Field> = m.editable.iter().filter(|f| f.is_file()).collect();
    let file_args: String = file_fields
        .iter()
        .map(|f| format!(", files.{} ?? null", f.name))
        .collect();
    let (file_state, file_current) = if file_fields.is_empty() {
        (String::new(), String::new())
    } else {
        let names = |value: &str| -> String {
            file_fields
                .iter()
                .map(|f| format!("{}: {value}", f.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        (
            format!(
                "\n  // The files chosen here, and the names of those the record has.\n  let files = $state({{ {} }});\n  let current = $state({{}});\n",
                names("null")
            ),
            format!(
                " current = {{ {} }};",
                file_fields
                    .iter()
                    .map(|f| format!("{0}: record.{0}", f.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    };
    let fields: String = m
        .editable
        .iter()
        .map(|f| {
            let label = field_label(l, f);
            let label_js = js_label(&label);
            let name = &f.name;
            if f.is_file() {
                // The first file field also takes a file dropped on the window.
                let drop = if file_fields.first().is_some_and(|first| first.name == f.name) {
                    " acceptsDrop"
                } else {
                    ""
                };
                return format!(
                    "    <Field name=\"{name}\" label={{{label_js}}}><FileField bind:file={{files.{name}}} current={{current.{name}}}{drop} /></Field>\n"
                );
            }
            // A stage isn't typed: it moves by its button, on the record (RFC 0107).
            if f.is_stage() {
                return String::new();
            }
            let required = if crate::make_resource::is_required(f) { " required" } else { "" };
            if let Some((view, pk)) = parent(f) {
                return format!(
                    "    <Field name=\"{name}\" label={{{label_js}}}{required}>\n      <Combobox bind:value={{form.{name}}} bind:label={{names.{name}}} options={{parents.{name}}} optionValue=\"{pk}\" optionLabel=\"{label}\" />\n    </Field>\n",
                    label = view.label,
                );
            }
            if f.is_person() || f.is_team() {
                // A person, from the people (RFC 0096); a team, from the teams (RFC 0102).
                return format!(
                    "    <Field name=\"{name}\" label={{{label_js}}}{required}>\n      <Combobox bind:value={{form.{name}}} bind:label={{names.{name}}} options={{parents.{name}}} optionValue=\"id\" optionLabel=\"name\" />\n    </Field>\n"
                );
            }
            match f.kind {
                Kind::Bool => format!(
                    "    <Field name=\"{name}\"><Checkbox bind:checked={{form.{name}}}>{label}</Checkbox></Field>\n"
                ),
                _ if is_textarea(f) => format!(
                    "    <Field name=\"{name}\" label={{{label_js}}}{required}><Textarea rows={{4}} bind:value={{form.{name}}} /></Field>\n"
                ),
                // An ISO date, or null; the form keeps "" for none, as the
                // other text fields do, so a required one says so.
                _ if f.format == Format::Date => format!(
                    "    <Field name=\"{name}\" label={{{label_js}}}{required}><DatePicker bind:value={{() => form.{name} || null, (v) => (form.{name} = v ?? \"\")}} /></Field>\n"
                ),
                kind => {
                    let attrs = match (kind, f.format) {
                        (_, Format::Email) => " type=\"email\"",
                        (Kind::Int, _) => " type=\"number\" step=\"1\"",
                        (Kind::Float, _) => " type=\"number\" step=\"any\"",
                        _ => "",
                    };
                    format!(
                        "    <Field name=\"{name}\" label={{{label_js}}}{required}><Input{attrs} bind:value={{form.{name}}} /></Field>\n"
                    )
                }
            }
        })
        .collect();
    let has = |kind: Kind| m.editable.iter().any(|f| f.kind == kind && !f.is_file());
    let mut controls = Vec::new();
    if has(Kind::Bool) {
        controls.push("Checkbox");
    }
    let is_date = |f: &Field| f.format == Format::Date && f.kind != Kind::Bool && !is_textarea(f);
    if m.editable
        .iter()
        .any(|f| !f.is_file() && is_date(f) && !named(f))
    {
        controls.push("DatePicker");
    }
    if m.editable.iter().any(|f| {
        !f.is_file() && f.kind != Kind::Bool && !is_textarea(f) && !named(f) && !is_date(f)
    }) {
        controls.push("Input");
    }
    // The parents, and the people (RFC 0096): searched, and named.
    let parents: Vec<(&Field, Option<&ParentView>)> = m
        .editable
        .iter()
        .filter(|f| named(f))
        .map(|f| (f, parent(f).map(|(view, _)| view)))
        .collect();
    if !parents.is_empty() {
        controls.push("Combobox");
    }
    // The parents' searches, and their names for the record being edited.
    let (parent_state, parent_names) = if parents.is_empty() {
        (String::new(), String::new())
    } else {
        let searches = parents
            .iter()
            .map(|(f, v)| match v {
                Some(v) => format!(
                    "    {}: (search) => api.{}_index({{ search, per_page: 20 }}),\n",
                    f.name, v.plural
                ),
                None if f.is_team() => {
                    format!("    {}: (search) => api.{p}_teams(search),\n", f.name)
                }
                None => format!("    {}: (search) => api.{p}_people(search),\n", f.name),
            })
            .collect::<String>();
        let empty = parents
            .iter()
            .map(|(f, _)| format!("{}: \"\"", f.name))
            .collect::<Vec<_>>()
            .join(", ");
        // Its id until its name comes, and the id if it can't be read.
        let ids = parents
            .iter()
            .map(|(f, _)| {
                format!(
                    "{0}: record.{0} == null ? \"\" : `#${{record.{0}}}`",
                    f.name
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let fetches = parents
            .iter()
            .map(|(f, v)| match v {
                Some(v) => format!(
                    "\n        if (record.{0} != null)\n          api.{1}_show(record.{0}).then((p) => (names.{0} = p.{2})).catch(() => {{}});",
                    f.name, v.plural, v.label
                ),
                None => format!(
                    "\n        if (record.{0} != null)\n          api.{p}_{1}(record.{0}).then((p) => (names.{0} = p.name)).catch(() => {{}});",
                    f.name,
                    if f.is_team() { "team" } else { "person" }
                ),
            })
            .collect::<String>();
        (
            format!(
                "\n  // A reference is picked from its parent's own list, searched as it's typed.\n  const parents = {{\n{searches}  }};\n  // The parents' names, shown in place of their ids; a pick sets its own.\n  let names = $state({{ {empty} }});\n"
            ),
            format!("\n        names = {{ {ids} }};{fetches}"),
        )
    };
    if m.editable.iter().any(|f| !f.is_file() && is_textarea(f)) {
        controls.push("Textarea");
    }
    if !file_fields.is_empty() {
        controls.push("FileField");
    }
    let mut ui = vec!["Button", "Callout", "Card", "Field", "Form"];
    if presence {
        ui.push("Presence");
    }
    ui.extend(controls);
    ui.sort_unstable();
    let ui = ui.join(", ");

    let created = l.js("created", &format!("{} created", humanize(human)));
    let saved = l.js("saved", &format!("{} saved", humanize(human)));
    let new_title = l.js("new", &format!("New {human}"));
    let edit_title = l.js("edit", &format!("Edit {human}"));
    let failed_load = l.js("failed_load", &format!("The {human} couldn't be loaded"));
    let save = l.m("save", "Save");
    let cancel = l.m("cancel", "Cancel");
    // Over the backend (RFC 0007): a save without an answer waits in the
    // outbox, and a refused one is fixed here and sent again.
    let (form_imports, form_props, write_effect, skip_load, resend, queued_catch) = match backend {
        Some(_) => {
            let queued = l.js("queued", "Saved — it will be sent when you're back online");
            let resent = l.js("resent", "Sent again");
            (
                "outbox, ",
                "let { params = {}, query = {} } = $props();\n  const id = $derived(params.id ? Number(params.id) : null);\n  // Fixing a write the server refused: its values, and the server's errors.\n  const write = $derived(query.write ? Number(query.write) : null);",
                "\n  let fixing = null;\n  $effect(() => {\n    const w = write === null ? null : $outbox.find((w) => w.id === write);\n    if (w && fixing !== w.id) {\n      fixing = w.id;\n      form = fromRecord({ ...blank(), ...w.body });\n      errors = w.errors ?? {};\n    }\n  });\n".to_string(),
                "    if (write !== null) return;\n",
                format!("      if (write !== null) {{\n        await outbox.retry(write, input);\n        toast({resent}, {{ variant: \"success\" }});\n        navigate(\"/{p}\");\n        return;\n      }}\n"),
                format!("      if (e?.kind === \"queued\") {{\n        toast({queued}, {{ variant: \"info\" }});\n        navigate(\"/{p}\");\n        return;\n      }}\n"),
            )
        }
        None => (
            "",
            "let { params = {} } = $props();\n  const id = $derived(params.id ? Number(params.id) : null);",
            String::new(),
            "",
            String::new(),
            String::new(),
        ),
    };

    format!(
        r#"{header}<script>
  import {{ navigate, {form_imports}toast{t} }} from "@elyra/runtime";
  import {{ {ui} }} from "@elyra/ui";
  import {{ api }} from "{bindings}";

  {form_props}

  let form = $state(blank());{file_state}{parent_state}{changed_state}
  // The fields' messages: the Form fills them from Laravel's 422 (or the
  // command's ValidationErrors), and a field shows its own.
  let errors = $state({{}});
  let loadError = $state("");

  function blank() {{
    return {{
{blanks}    }};
  }}

  // Editing: start from the record.
  $effect(() => {{
{skip_load}    errors = {{}};
    if (id === null) {{
      form = blank();
      return;
    }}
    api
      .{p}_show(id)
      .then((record) => {{
        form = fromRecord(record);{file_current}{parent_names}{changed_loaded}
      }})
      .catch((e) => (loadError = message(e)));
  }});

  function fromRecord(record) {{
    return {{
{from_record}    }};
  }}
{write_effect}
  // The form as the command's input: empty optional text is `null`.
  function payload() {{
    return {{
{payload}    }};
  }}

  const number = (value) =>
    value === "" || value === null || value === undefined || Number.isNaN(Number(value))
      ? null
      : Number(value);
{json_helper}
  // The Form runs this, and shows what it throws: a validation failure under
  // its fields, anything else at the top.
  async function save() {{
{json_check}    try {{
{resend}      const record =
        id === null ? await api.{p}_store(input{file_args}) : await api.{p}_update(id, input{file_args});
      toast(id === null ? {created} : {saved}, {{ variant: "success" }});
      navigate(`/{p}/${{record.{pk}}}`);
    }} catch (e) {{
{queued_catch}      throw e;
    }}
  }}

  const message = (e) => e?.detail ?? e?.message ?? String(e);
</script>

<Card title={{id === null ? {new_title} : {edit_title}}}>
{presence_actions}  {{#if loadError}}<Callout variant="danger" title={{{failed_load}}}>{{loadError}}</Callout>{{/if}}
  <Form onsubmit={{save}} bind:errors>
{fields}    <div class="actions">
      <Button type="submit" variant="primary">{save}</Button>
      <Button href={{id === null ? "/{p}" : `/{p}/${{id}}`}}>{cancel}</Button>
    </div>
  </Form>
</Card>

<style>
  .actions {{ display: flex; gap: 8px; }}
</style>
"#,
        header = header("The form, for create and edit", n),
        // Editing: who else has it open, before both save; and, once it's
        // changed, telling them it's being edited.
        presence_actions = if presence {
            format!("  {{#snippet actions()}}{{#if id !== null}}<Presence channel={{`{p}.${{id}}`}} editing={{changed}} />{{/if}}{{/snippet}}\n")
        } else {
            String::new()
        },
        changed_state = if presence {
            "\n  // The record as loaded: changed from it, the others hear it's being edited.\n  let loaded = $state(null);\n  const changed = $derived(loaded !== null && JSON.stringify(form) !== loaded);"
        } else {
            ""
        },
        changed_loaded = if presence {
            "\n        loaded = JSON.stringify(form);"
        } else {
            ""
        },
        t = l.import(),
    )
}

pub(crate) fn render_show(
    m: &ModelInfo,
    n: &Names,
    bindings: &str,
    l: &mut Labels,
    backend: Option<&str>,
    gate: bool,
    presence: bool,
) -> String {
    let p = &n.plural;
    let pk = &m.pk;
    let human = &n.human;
    // The card's title, as a JavaScript expression.
    let heading = match title_field(m) {
        Some(f) => format!("record.{}", f.name),
        None => format!("`{} #${{record.{pk}}}`", humanize(human)),
    };
    let rows: String = m
        .editable
        .iter()
        .map(|f| {
            let value = if f.is_file() {
                // A file (RFC 0009): its name, which downloads it.
                format!(
                    "{{#if record.{0}}}<button class=\"link\" onclick={{() => download(\"{0}\")}}>{{record.{0}}}</button>{{:else}}—{{/if}}",
                    f.name
                )
            } else if let Some((view, _)) = parent(f) {
                // A parent with its own resource: its name, which opens it.
                format!(
                    "{{#if record.{0} == null}}—{{:else}}<a href={{href(`/{1}/${{record.{0}}}`)}}>{{names.{0} ?? `#${{record.{0}}}`}}</a>{{/if}}",
                    f.name, view.plural
                )
            } else if f.is_stage() {
                // Its stage, and the ways on the user may take (RFC 0107).
                format!("<Stage of={{() => api.{p}_stage(id)}} onmove={{(to) => api.{p}_move(id, to)}} />")
            } else if f.is_team() {
                // A team: its initial and name (RFC 0102).
                format!(
                    "<Team team={{record.{0} == null ? null : {{ id: record.{0}, name: names.{0} ?? `#${{record.{0}}}` }}}} />",
                    f.name
                )
            } else if f.is_person() {
                // A person: their avatar and name (RFC 0096).
                format!(
                    "<Person person={{record.{0} == null ? null : {{ id: record.{0}, name: names.{0} ?? `#${{record.{0}}}` }}}} />",
                    f.name
                )
            } else {
                display(f, "record", l)
            };
            format!(
                "      <dt>{}</dt>\n      <dd>{value}</dd>\n",
                field_label(l, f)
            )
        })
        .collect();
    // A record given to a team, taken by one of it (RFC 0102): the first of each.
    let team_field = m.editable.iter().find(|f| f.is_team());
    let person_field = m.editable.iter().find(|f| f.is_person());
    let file_fields: Vec<&Field> = m.editable.iter().filter(|f| f.is_file()).collect();
    let (show_import, download_fn, link_css) = if file_fields.is_empty() {
        ("", String::new(), "")
    } else {
        let saved_js = l.js("downloaded", "Saved");
        let map = file_fields
            .iter()
            .map(|f| format!("{0}: api.{p}_{0}", f.name))
            .collect::<Vec<_>>()
            .join(", ");
        (
            "dialog, ",
            format!(
                r#"
  // A file: saved where the user chooses, under its name.
  const downloads = {{ {map} }};
  async function download(field) {{
    const to = await dialog.save({{ defaultName: record[field] ?? undefined }});
    if (!to) return;
    try {{
      await downloads[field](id, to);
      toast({saved_js}, {{ variant: "success" }});
    }} catch (e) {{
      toast(message(e), {{ variant: "error" }});
    }}
  }}
"#
            ),
            "  .link { background: none; border: 0; padding: 0; color: var(--elyra-accent); cursor: pointer; text-decoration: underline; font: inherit; }\n",
        )
    };
    // Each parent with its own resource, live: a rename there shows here.
    // Followed by its id, so an edit of the record doesn't reopen it, and
    // not while the record itself is gone.
    let parent_stores: String = m
        .editable
        .iter()
        .filter(|f| named(f))
        .map(|f| match parent(f) {
            Some((view, _)) => format!(
                "  const {0} = $derived(error ? null : (record?.{0} ?? null));\n  $effect(() => {{\n    if ({0} === null) return;\n    return live.{1}_show({0}).subscribe((s) => (names.{0} = s.value?.{2}));\n  }});\n",
                f.name, view.plural, view.label
            ),
            // A person's name, from the people (RFC 0096); a team's, from the teams (RFC 0102).
            None => format!(
                "  const {0} = $derived(error ? null : (record?.{0} ?? null));\n  $effect(() => {{\n    if ({0} === null) return;\n    api.{p}_{1}({0}).then((p) => (names.{0} = p.name)).catch(() => {{}});\n  }});\n",
                f.name,
                if f.is_team() { "team" } else { "person" }
            ),
        })
        .collect();
    let href_import = if !m.editable.iter().any(|f| parent(f).is_some()) {
        ""
    } else {
        "href, "
    };
    let parent_stores = if parent_stores.is_empty() {
        String::new()
    } else {
        format!("\n  // The parents' names, from their own live records.\n  let names = $state({{}});\n{parent_stores}")
    };
    let confirm_delete = l.js("confirm_delete", &format!("Delete this {human}?"));
    let delete_js = l.js("delete", "Delete");
    let deleted = l.js("deleted", &format!("{} deleted", humanize(human)));
    let edit = l.m("edit_action", "Edit");
    let delete_m = l.m("delete", "Delete");
    let back = l.m("back", "Back");
    let loading = l.js("loading", "Loading…");
    // Over the backend (RFC 0007): a delete without an answer waits too.
    let remove_catch = match backend {
        Some(_) => {
            let deleted_offline = l.js(
                "deleted_offline",
                "Deleted — it will be sent when you're back online",
            );
            format!(
                "      if (e?.kind === \"queued\") {{\n        toast({deleted_offline}, {{ variant: \"info\" }});\n        navigate(\"/{p}\");\n      }} else toast(message(e), {{ variant: \"error\" }});\n"
            )
        }
        None => "      toast(message(e), { variant: \"error\" });\n".into(),
    };

    // The conversation beside the history (RFC 0092).
    let comments_body = if m.comments {
        let who = if backend.is_some() {
            format!(
                "  people={{(search) => api.{p}_comment_people(id, search)}}\n  me={{$auth.user?.id}}\n  channel={{`{p}.${{id}}`}}\n  {{queued}}\n"
            )
        } else {
            "  me={null}\n  watch={$talk.value}\n".to_string()
        };
        format!(
            "<Comments\n  of={{(before) => api.{p}_comments(id, before)}}\n  onpost={{(body) => api.{p}_comment(id, body)}}\n  onedit={{(comment, body) => api.{p}_comment_edit(id, comment.id, body)}}\n  ondelete={{(comment) => api.{p}_comment_delete(id, comment.id)}}\n{who}/>\n"
        )
    } else {
        String::new()
    };
    // Who changed what, and when (RFC 0089).
    let history_body = if m.history {
        let fields = m
            .editable
            .iter()
            .map(|f| {
                format!(
                    "{}: {}",
                    f.name,
                    l.js(&format!("fields.{}", f.name), &humanize(&f.name))
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "<History\n  of={{(before) => api.{p}_history(id, before)}}\n  onputback={{(line, fields) => api.{p}_put_back(id, line.id, fields)}}\n  onputbackbatch={{(line) => api.{p}_put_back_batch(line.batch)}}\n  watch={{record}}\n  fields={{{{ {fields} }}}}\n/>\n"
        )
    } else {
        String::new()
    };
    // One card for both, a tab each (RFC 0093); else the one there is.
    let indent = |body: &str, by: &str| {
        body.lines()
            .map(|line| format!("{by}{line}\n"))
            .collect::<String>()
    };
    let activity_card = match (m.comments, m.history) {
        (true, true) => format!(
            "  <Card title={{{activity}}}>\n    <Tabs\n      bind:value={{tab}}\n      tabs={{[\n        {{ id: \"comments\", label: {comments} }},\n        {{ id: \"history\", label: {history} }},\n      ]}}\n    >\n      {{#snippet panel(shown)}}\n        {{#if shown === \"comments\"}}\n{c}        {{:else}}\n{h}        {{/if}}\n      {{/snippet}}\n    </Tabs>\n  </Card>\n",
            activity = l.js("activity", "Activity"),
            comments = l.js("comments", "Comments"),
            history = l.js("history", "History"),
            c = indent(&comments_body, "          "),
            h = indent(&history_body, "          "),
        ),
        (true, false) => format!(
            "  <Card title={{{}}}>\n{}  </Card>\n",
            l.js("comments", "Comments"),
            indent(&comments_body, "    ")
        ),
        (false, true) => format!(
            "  <Card title={{{}}}>\n{}  </Card>\n",
            l.js("history", "History"),
            indent(&history_body, "    ")
        ),
        (false, false) => String::new(),
    };

    format!(
        r#"{header}<script>
  import {{ {auth_import}{can_import}{show_import}{href_import}navigate, {outbox_import}toast{t} }} from "@elyra/runtime";
  import {{ {approval_ui}Button, Callout, Card, {comments_import}{due_import}{history_import}{person_import}{presence_import}{remind_import}Spinner{stage_ui}{tabs_import}{team_import}{watch_import} }} from "@elyra/ui";
  import {{ api, live }} from "{bindings}";

  let {{ params }} = $props();
  const id = $derived(Number(params.id));

  // Live: an edit in another window shows up here, and a delete there turns
  // this into "not found".
  const current = $derived(live.{p}_show(id));
  const record = $derived($current.value ?? null);
  const error = $derived($current.error ? message($current.error) : "");
{parent_stores}{comments_store}
  // The Delete button has asked already.
  async function remove() {{
    try {{
      await api.{p}_destroy(id);
      toast({deleted}, {{ variant: "success" }});
      navigate("/{p}");
    }} catch (e) {{
{remove_catch}    }}
  }}

{download_fn}
  const message = (e) => e?.detail ?? e?.message ?? String(e);
</script>

{{#if error}}
  <div class="missing">
    <Callout variant="danger">{{error}}</Callout>
    <div><Button href="/{p}">{back}</Button></div>
  </div>
{{:else if record}}
  <Card title={{{heading}}}>
{presence_actions}    <dl>
{rows}    </dl>
{take_it}    {{#snippet footer()}}
      {edit_open}<Button variant="primary" href={{`/{p}/${{id}}/edit`}}>{edit}</Button>{edit_close}
      {delete_open}<Button variant="danger" confirm={{{confirm_delete}}} confirmLabel={{{delete_js}}} onclick={{remove}}>{delete_m}</Button>{delete_close}
      <Button href="/{p}">{back}</Button>
    {{/snippet}}
  </Card>
{approval_card}{activity_card}{{:else}}
  <Spinner label={{{loading}}} />
{{/if}}

<style>
  dl {{ display: grid; grid-template-columns: max-content 1fr; gap: 8px 16px; margin: 0; }}
  dt {{ color: var(--elyra-muted); }}
  dd {{ margin: 0; min-width: 0; overflow-wrap: anywhere; }}
  .missing {{ display: grid; gap: 12px; max-width: 520px; }}
{link_css}</style>
"#,
        header = header("The detail view", n),
        can_import = if gate { "can, " } else { "" },
        history_import = if m.history { "History, " } else { "" },
        comments_import = if m.comments { "Comments, " } else { "" },
        due_import = if m.editable.iter().any(|f| f.due) { "DueBadge, " } else { "" },
        person_import = if m.editable.iter().any(Field::is_person) { "Person, " } else { "" },
        stage_ui = if m.editable.iter().any(Field::is_stage) { ", Stage" } else { "" },
        // A team field (RFC 0102): its name, and *Take it* when there's a person field too.
        team_import = match (team_field, person_field) {
            (Some(_), Some(_)) => ", TakeIt, Team",
            (Some(_), None) => ", Team",
            _ => "",
        },
        take_it = match (team_field, person_field) {
            (Some(t), Some(pf)) => format!(
                "    <TakeIt can={{record.{0} != null && !record.{1}}} ontake={{() => api.{p}_take(id)}} />\n",
                t.name, pf.name
            ),
            _ => String::new(),
        },
        approval_ui = if m.approval { "Approval, " } else { "" },
        // Sent to someone to approve (RFC 0097).
        approval_card = if m.approval {
            format!(
                "  <Card title={{{}}}>\n    <Approval\n      of={{() => api.{p}_approval(id)}}\n      onask={{(person, note, then) => api.{p}_ask_approval(id, person, note, then)}}\n      onapprove={{() => api.{p}_approve(id)}}\n      ondecline={{(reason) => api.{p}_decline(id, reason)}}\n      onwithdraw={{() => api.{p}_withdraw_approval(id)}}\n      people={{(search) => api.{p}_people(search)}}\n      watch={{record}}\n    />\n  </Card>\n",
                l.js("approval", "Approval")
            )
        } else {
            String::new()
        },
        auth_import = if m.comments && backend.is_some() {
            "auth, "
        } else {
            ""
        },
        outbox_import = if m.comments && backend.is_some() {
            "outbox, "
        } else {
            ""
        },
        tabs_import = if m.comments && m.history { ", Tabs" } else { "" },
        activity_card = activity_card,
        // Locally the comments' live query says when to read them again;
        // over Laravel, the ones saved offline wait in the outbox.
        comments_store = match (m.comments, backend) {
            (false, _) => String::new(),
            (true, None) => format!(
                "  // The comments: live, so one posted in another window shows here (RFC 0092).\n  \
                 const talk = $derived(live.{p}_comments(id, null));\n"
            ),
            (true, Some(api)) => format!(
                "  // The comments saved offline, waiting in the outbox (RFC 0093).\n  \
                 const queued = $derived($outbox.filter((w) => w.path.split(\"?\")[0].startsWith(`{api}/${{id}}/comments`)));\n"
            ),
        } + if m.comments && m.history {
            "  // The Activity card's tab (RFC 0093).\n  let tab = $state(\"comments\");\n"
        } else {
            ""
        },
        presence_import = if presence { "Presence, " } else { "" },
        remind_import = if m.reminders { "Remind, " } else { "" },
        watch_import = if m.watch { ", Watch" } else { "" },
        // Who else has it open, on the web or another desktop; whether the
        // user watches it (RFC 0094); and their reminders on it (RFC 0095).
        presence_actions = {
            let mut header = String::new();
            if presence {
                header.push_str(&format!("<Presence channel={{`{p}.${{id}}`}} />"));
            }
            if m.watch {
                header.push_str(&format!(
                    "<Watch of={{() => api.{p}_watching(id)}} onwatch={{(on) => api.{p}_watch(id, on)}} />"
                ));
            }
            if m.reminders {
                header.push_str(&format!(
                    "<Remind of={{() => api.{p}_reminders(id)}} onremind={{(at, note) => api.{p}_remind(id, at, note)}} ondone={{(r) => api.{p}_reminder_done(id, r.id)}} ondelete={{(r) => api.{p}_reminder_delete(id, r.id)}} />"
                ));
            }
            if header.is_empty() {
                String::new()
            } else {
                format!("    {{#snippet actions()}}{header}{{/snippet}}\n")
            }
        },
        edit_open = if gate {
            format!("{{#if record.can?.update ?? $can(\"{p}.update\")}}")
        } else {
            String::new()
        },
        edit_close = if gate { "{/if}" } else { "" },
        delete_open = if gate {
            format!("{{#if record.can?.delete ?? $can(\"{p}.delete\")}}")
        } else {
            String::new()
        },
        delete_close = if gate { "{/if}" } else { "" },
        t = l.import(),
    )
}

/// The view files, rendered, plus the labels they use.
#[cfg(test)]
pub(crate) fn render(
    m: &ModelInfo,
    n: &Names,
    bindings: &str,
    i18n: bool,
    backend: Option<&str>,
) -> (Vec<(String, String)>, Vec<Label>) {
    render_with(m, n, bindings, i18n, backend, false, false, false)
}

/// The views; `gate` hides what the signed-in user may not do, by the
/// backend's abilities (RFC 0010), for a resource with abilities over it;
/// `presence` shows who else has a record open (RFC 0015); `inline` edits
/// the list's cells where they are (RFC 0078).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_with(
    m: &ModelInfo,
    n: &Names,
    bindings: &str,
    i18n: bool,
    backend: Option<&str>,
    gate: bool,
    presence: bool,
    inline: bool,
) -> (Vec<(String, String)>, Vec<Label>) {
    let mut l = Labels::new(&n.plural, i18n);
    let files = vec![
        (
            "index.js".to_string(),
            render_index_js(m, n, bindings, gate),
        ),
        (
            "Index.svelte".to_string(),
            render_index(m, n, bindings, &mut l, backend, gate, inline),
        ),
        (
            "Form.svelte".to_string(),
            render_form(m, n, bindings, &mut l, backend, presence),
        ),
        (
            "Show.svelte".to_string(),
            render_show(m, n, bindings, &mut l, backend, gate, presence),
        ),
    ];
    (files, l.used().to_vec())
}

// ---------------------------------------------------------------------------
// lang/en.json
// ---------------------------------------------------------------------------

/// The labels as a JSON object, nested on `.`, indented for depth 1.
fn labels_json(labels: &[(String, String)]) -> String {
    let q = |s: &str| serde_json::to_string(s).expect("a string");
    let mut top: Vec<String> = Vec::new();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (key, en) in labels {
        match key.split_once('.') {
            Some((group, rest)) => {
                let line = format!("      {}: {}", q(rest), q(en));
                match groups.iter_mut().find(|(g, _)| g == group) {
                    Some((_, lines)) => lines.push(line),
                    None => groups.push((group.to_string(), vec![line])),
                }
            }
            None => top.push(format!("    {}: {}", q(key), q(en))),
        }
    }
    for (group, lines) in groups {
        top.push(format!(
            "    {}: {{\n{}\n    }}",
            q(&group),
            lines.join(",\n")
        ));
    }
    format!("{{\n{}\n  }}", top.join(",\n"))
}

/// Add `"<ns>": { … }` to a translation file, textually, so the rest of the
/// file keeps its formatting. Returns the new text, or `None` when `ns` is
/// already there (it's the user's then — nothing is changed).
pub(crate) fn merge_labels(
    text: &str,
    ns: &str,
    labels: &[(String, String)],
) -> Result<Option<String>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("isn't valid JSON ({e})"))?;
    let Some(object) = parsed.as_object() else {
        return Err("isn't a JSON object".into());
    };
    if object.contains_key(ns) {
        return Ok(None);
    }
    let end = text.rfind('}').expect("an object ends with }");
    let before = text[..end].trim_end();
    let comma = if object.is_empty() { "" } else { "," };
    let block = format!(
        "{before}{comma}\n  {}: {}\n}}\n",
        serde_json::to_string(ns).expect("a string"),
        labels_json(labels)
    );
    serde_json::from_str::<serde_json::Value>(&block)
        .map_err(|e| format!("merging would produce invalid JSON ({e})"))?;
    Ok(Some(block))
}

/// The folder the views go in, relative to the project root.
pub(crate) fn view_dir(frontend_dir: &Path, n: &Names) -> PathBuf {
    frontend_dir.join("src").join("resources").join(&n.plural)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_resource::{names, tests::customer};

    #[test]
    fn bindings_are_imported_relative_to_the_views() {
        let views = Path::new("app/src/resources/customers");
        assert_eq!(
            bindings_import(views, Path::new("app/src/bindings.ts")),
            "../../bindings"
        );
        assert_eq!(
            bindings_import(views, Path::new("app/src/lib/api.ts")),
            "../../lib/api"
        );
        assert_eq!(
            bindings_import(
                Path::new("example/app/src/resources/x"),
                Path::new("example/app/src/bindings.ts")
            ),
            "../../bindings"
        );
    }

    #[test]
    fn labels_are_plain_or_translated() {
        let mut plain = Labels::new("customers", false);
        assert_eq!(plain.m("save", "Save"), "Save");
        assert_eq!(plain.js("save", "Save"), "\"Save\"");
        assert_eq!(
            plain.mp(
                "range",
                ":from–:to of :total",
                &[("from", "a"), ("to", "b"), ("total", "c")]
            ),
            "{a}–{b} of {c}"
        );
        let mut t = Labels::new("customers", true);
        assert_eq!(t.m("save", "Save"), "{$t(\"customers.save\")}");
        assert_eq!(t.js("save", "Save"), "$t(\"customers.save\")");
        assert_eq!(
            t.mp("range", ":from of :total", &[("from", "a"), ("total", "c")]),
            "{$t(\"customers.range\", { from: a, total: c })}"
        );
        assert_eq!(t.used().len(), 2, "a key is recorded once");
    }

    #[test]
    fn inline_edits_the_lists_cells_through_the_update_command() {
        let m = customer();
        let n = names("Customer");
        let index = |backend: Option<&str>, gate: bool, inline: bool| {
            let (files, _) = render_with(
                &m,
                &n,
                "../../bindings",
                false,
                backend,
                gate,
                false,
                inline,
            );
            files
                .into_iter()
                .find(|(f, _)| f == "Index.svelte")
                .unwrap()
                .1
        };
        let plain = index(None, false, false);
        assert!(
            !plain.contains("edit:") && !plain.contains("onedit"),
            "{plain}"
        );

        let list = index(None, false, true);
        for needle in [
            // The first opens the record; the rest by their kind.
            "{ key: \"phone\", label: \"Phone\", filter: \"text\", groupable: true, edit: \"text\" },",
            "{ key: \"credit\", label: \"Credit\", filter: \"range\", groupable: true, edit: \"number\" },",
            "{ key: \"visits\", label: \"Visits\", filter: \"range\", groupable: true, edit: \"number\" },",
            "  const inputOf = (row) => ({\n    name: row.name,\n    email: row.email,\n",
            "    tags: row.tags,\n",
            "    await api.customers_update(row.id, { ...inputOf(row), ...values });\n",
            "  async function edit(row, values) {\n",
            "    oneditrow={edit}\n",
            "    onsetmany={setMany}\n",
            "    return await api.customers_update_many(ids, values);\n",
            // A new row (RFC 0081): the first column typed in it, the store and destroy commands.
            "{ key: \"name\", label: \"Name\", pin: true, filter: \"text\", groupable: true, create: \"text\" },",
            "    return await api.customers_store({ ...blankInput(), ...values });\n",
            "    await api.customers_destroy(row.id);\n",
            "    oncreate={createRow}\n",
            "    ondelete={destroyRow}\n",
        ] {
            assert!(list.contains(needle), "{needle}\n---\n{list}");
        }
        // Past the list's columns, a field's kind is still its editor's.
        let kind = |name: &str| m.editable.iter().find(|f| f.name == name).unwrap().edit();
        assert_eq!((kind("active"), kind("tags")), (Some("boolean"), None));
        // A column named other than its field, and JSON, aren't edited.
        assert!(
            list.contains(
                "{ key: \"email_address\", label: \"Email\", filter: \"text\", groupable: true },"
            ),
            "{list}"
        );
        assert!(
            !list.contains("key: \"tags\", label: \"Tags\", edit"),
            "{list}"
        );
        assert!(!list.contains("editable="), "only a gated list asks");
        // Nothing the list declares is declared twice (its own `remove` and the new row's).
        for listed in [&list, &plain] {
            let mut names: Vec<&str> = listed
                .lines()
                .filter_map(|l| l.trim().strip_prefix("async function "))
                .filter_map(|l| l.split('(').next())
                .collect();
            let all = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), all, "{listed}");
        }

        // Over the backend, gated: the user's ability, and a queued write is done.
        let gated = index(Some("/api/customers"), true, true);
        for needle in [
            "    editable={(row) => row.can?.update ?? $can(\"customers.update\")}\n",
            "      if (e?.kind !== \"queued\") throw e;\n",
            "    creatable={$can(\"customers.create\")}\n",
            "    ondelete={$can(\"customers.delete\") ? destroyRow : undefined}\n",
            "      return await api.customers_store({ ...blankInput(), ...values });\n",
        ] {
            assert!(gated.contains(needle), "{needle}\n---\n{gated}");
        }
    }

    #[test]
    fn the_palette_finds_a_record_by_its_name() {
        let m = customer();
        let n = names("Customer");
        let (files, _) = render(&m, &n, "../../bindings", false, None);
        let index = &files.iter().find(|(f, _)| f == "index.js").unwrap().1;
        for needle in [
            "import { navigate } from \"@elyra/runtime\";\nimport { api } from \"../../bindings\";\n\nexport const routes = {",
            "export const search = {\n  id: \"customers\",\n  title: \"Customers\",\n  search: async (query) => {",
            "const page = await api.customers_index({ search: query, per_page: 5 });",
            "title: String(r.name),",
            "subtitle: \"Customer\",",
            "action: () => navigate(`/customers/${r.id}`),",
        ] {
            assert!(index.contains(needle), "{needle}\n---\n{index}");
        }
        assert!(!index.contains("can:"), "only gated views ask can");

        // Gated by the backend's abilities: only for who may see them.
        let (files, _) = render_with(
            &m,
            &n,
            "../../bindings",
            false,
            Some("/api/customers"),
            true,
            false,
            false,
        );
        let index = &files.iter().find(|(f, _)| f == "index.js").unwrap().1;
        assert!(
            index.contains("  title: \"Customers\",\n  can: \"customers.view\",\n"),
            "{index}"
        );

        // Nothing to call a record by: no search.
        let specs: Vec<String> = vec!["amount:float".into(), "note:string?".into()];
        let m = crate::resource_generate::model_from_fields(
            "Payment",
            &specs,
            Path::new("/nowhere/src"),
        )
        .unwrap();
        let (files, _) = render(&m, &names("Payment"), "../../bindings", false, None);
        let index = &files.iter().find(|(f, _)| f == "index.js").unwrap().1;
        assert!(!index.contains("search"), "{index}");
        assert!(!index.contains("import {"), "{index}");
        assert!(
            index.contains("export const nav = [{ label: \"Payments\", path: \"/payments\" }];")
        );
    }

    #[test]
    fn with_presence_the_detail_and_edit_views_show_who_else_is_there() {
        let m = customer();
        let n = names("Customer");
        let (files, _) = render_with(
            &m,
            &n,
            "../../bindings",
            false,
            Some("/api/customers"),
            false,
            true,
            false,
        );
        let get = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let show = get("Show.svelte");
        assert!(
            show.contains(
                "import { Button, Callout, Card, Presence, Spinner } from \"@elyra/ui\";"
            ),
            "{show}"
        );
        assert!(
            show.contains("  <Card title={record.name}>\n    {#snippet actions()}<Presence channel={`customers.${id}`} />{/snippet}\n    <dl>"),
            "{show}"
        );
        let form = get("Form.svelte");
        assert!(
            form.contains(", Presence, ") || form.contains("Presence, "),
            "{form}"
        );
        assert!(
            form.contains("{#snippet actions()}{#if id !== null}<Presence channel={`customers.${id}`} editing={changed} />{/if}{/snippet}"),
            "only when editing\n{form}"
        );
        // Changed from the record as loaded: the others hear it.
        assert!(
            form.contains("  let loaded = $state(null);\n  const changed = $derived(loaded !== null && JSON.stringify(form) !== loaded);"),
            "{form}"
        );
        assert!(
            form.contains("form = fromRecord(record);")
                && form.contains("\n        loaded = JSON.stringify(form);"),
            "{form}"
        );

        // Without it: neither.
        let (files, _) = render_with(
            &m,
            &n,
            "../../bindings",
            false,
            Some("/api/customers"),
            false,
            false,
            false,
        );
        for (_, text) in &files {
            assert!(!text.contains("Presence"), "{text}");
        }
    }

    #[test]
    fn views_follow_the_fields() {
        let m = customer();
        let n = names("Customer");
        let (files, labels) = render(&m, &n, "../../bindings", false, None);
        let get = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;

        let index = get("Index.svelte");
        assert!(index.contains("import { Button, Empty, Table } from \"@elyra/ui\";"));
        assert!(index.contains("const list = $derived(live.customers_index(query));"));
        assert!(index.contains("<Table\n    page={list}\n    bind:query"));
        // Copy table and Save as CSV take every row the user's query
        // matches, page by page through the same command (RFC 0073).
        assert!(
            index.contains(
                "    bind:query\n    every={(q) => api.customers_index(q)}\n    {columns}\n"
            ),
            "{index}"
        );
        // Space shows a row in Quick Look (RFC 0041), at its own route.
        assert!(
            index.contains("    preview={(row) => `/customers/${row.id}`}\n"),
            "{index}"
        );
        // Its columns' widths, which it shows and their order are the
        // user's (RFC 0068), kept under its name.
        assert!(
            index.contains("    search\n    resizable\n    choosable\n    views={[]}\n    bind:view\n    persist=\"customers\"\n"),
            "{index}"
        );
        assert!(
            index.contains(", resize: (v) => `Resize ${v}` }}"),
            "{index}"
        );
        assert!(
            !index.contains("<style>\n  table"),
            "the table is the component's"
        );
        assert!(
            !index.contains("version"),
            "nothing reloads a live list by hand"
        );
        let show = &files.iter().find(|(f, _)| f == "Show.svelte").unwrap().1;
        assert!(show.contains("const current = $derived(live.customers_show(id));"));
        assert!(
            index.contains(
                "{ key: \"email_address\", label: \"Email\", filter: \"text\", groupable: true },"
            ),
            "sorts and filters by column, not field"
        );
        // The first column, the record's link, is pinned (RFC 0075); no other.
        assert!(
            index.contains(
                "{ key: \"name\", label: \"Name\", pin: true, filter: \"text\", groupable: true },"
            ),
            "{index}"
        );
        assert_eq!(index.matches("pin: true").count(), 1, "{index}");
        // Each column's filter, as the command takes it (RFC 0069), and
        // the user may group by it (RFC 0074).
        assert!(
            index.contains(
                "{ key: \"credit\", label: \"Credit\", filter: \"range\", groupable: true },"
            ),
            "{index}"
        );
        assert!(
            index.contains("let query = $state({ search: null, filters: null, sort: \"id\""),
            "{index}"
        );
        // Its view is in its route, both ways (RFC 0070).
        assert!(
            index.contains("const wanted = $route.query?.view ?? null;"),
            "{index}"
        );
        assert!(
            index.contains(
                "navigate(\"/customers\", { replace: true, query: now ? { view: now } : {} });"
            ),
            "{index}"
        );
        assert!(index.contains("{:else if col.key === \"email_address\"}{row.email}"));
        assert!(index.contains(
            "{#if col.key === \"name\"}<a href={href(`/customers/${row.id}`)}>{row.name}</a>"
        ));
        assert!(index.contains("{:else if col.key === \"phone\"}{row.phone ?? \"—\"}"));
        assert!(index.contains("total: (v) => `${v} in all`"));
        assert!(
            !index.contains("JSON.stringify(row.tags)"),
            "JSON fields stay out of the table"
        );
        assert!(!index.contains("$t("));

        let form = get("Form.svelte");
        assert!(form.contains("import { Button, Callout, Card, Checkbox, Field, Form, Input, Textarea } from \"@elyra/ui\";"));
        assert!(form.contains("<Field name=\"credit\" label={\"Credit\"} required><Input type=\"number\" step=\"any\" bind:value={form.credit} /></Field>"));
        assert!(form.contains("<Field name=\"visits\" label={\"Visits\"} required><Input type=\"number\" step=\"1\" bind:value={form.visits} /></Field>"));
        assert!(form.contains(
            "<Field name=\"phone\" label={\"Phone\"}><Input bind:value={form.phone} /></Field>"
        ));
        assert!(form.contains(
            "<Field name=\"active\"><Checkbox bind:checked={form.active}>Active</Checkbox></Field>"
        ));
        assert!(form.contains("<Textarea rows={4} bind:value={form.tags} />"));
        assert!(form.contains("phone: form.phone === \"\" ? null : form.phone,"));
        assert!(form.contains("tags: json(\"tags\", form.tags),"));
        assert!(form.contains("<Form onsubmit={save} bind:errors>"));
        assert!(
            form.contains("      throw e;\n"),
            "the Form shows what save throws"
        );
        assert!(!form.contains("validationErrors"), "the Form reads the bag");

        let show = get("Show.svelte");
        assert!(show.contains("<Card title={record.name}>"));
        assert!(show.contains("<code>{JSON.stringify(record.tags)}</code>"));

        let routes = get("index.js");
        assert!(routes.contains("\"/customers/:id/edit\": () => import(\"./Form.svelte\")"));
        assert!(labels
            .iter()
            .any(|(k, v)| k == "fields.email" && v == "Email"));
    }

    #[test]
    fn with_lang_every_label_is_a_key() {
        let (files, labels) = render(
            &customer(),
            &names("Customer"),
            "../../bindings",
            true,
            None,
        );
        let form = &files.iter().find(|(f, _)| f == "Form.svelte").unwrap().1;
        assert!(form.contains("import { navigate, toast, t } from \"@elyra/runtime\";"));
        assert!(form
            .contains("<Field name=\"credit\" label={$t(\"customers.fields.credit\")} required>"));
        let index = &files.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        assert!(index.contains("total: (v) => $t(\"customers.total\", { total: v })"));
        // Every key the views use has an English default.
        for (_, src) in &files {
            for part in src.split("$t(\"customers.").skip(1) {
                let key = &part[..part.find('"').unwrap()];
                assert!(labels.iter().any(|(k, _)| k == key), "no default for {key}");
            }
        }
    }

    #[test]
    fn merging_labels_keeps_the_file_and_never_overwrites() {
        let labels = vec![
            ("title".to_string(), "Customers".to_string()),
            ("fields.name".to_string(), "Name".to_string()),
            ("fields.email".to_string(), "Email \"work\"".to_string()),
        ];
        let text = "{\n    \"welcome\": \"Hi\",\n    \"nav\": { \"home\": \"Home\" }\n}\n";
        let merged = merge_labels(text, "customers", &labels).unwrap().unwrap();
        assert!(merged.starts_with(
            "{\n    \"welcome\": \"Hi\",\n    \"nav\": { \"home\": \"Home\" },\n  \"customers\""
        ));
        let v: serde_json::Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(v["customers"]["fields"]["email"], "Email \"work\"");
        assert_eq!(v["welcome"], "Hi");

        assert_eq!(
            merge_labels(&merged, "customers", &labels).unwrap(),
            None,
            "already there"
        );
        let empty = merge_labels("{}", "customers", &labels).unwrap().unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&empty).unwrap()["customers"]["title"],
            "Customers"
        );
        assert!(merge_labels("[1]", "customers", &labels).is_err());
        assert!(merge_labels("{ nope", "customers", &labels).is_err());
    }

    #[test]
    fn what_the_user_may_not_do_is_hidden() {
        let (files, _) = render_with(
            &customer(),
            &names("Customer"),
            "../../bindings",
            false,
            Some("/api/customers"),
            true,
            false,
            false,
        );
        let view = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let index = view("Index.svelte");
        for needle in [
            "import { can, connection, href, navigate, outbox, route, toast } from \"@elyra/runtime\";",
            "<Button variant=\"primary\" href=\"/customers/new\" can=\"customers.create\">",
            "{#if row.can?.delete ?? $can(\"customers.delete\")}<Button size=\"sm\" variant=\"danger\"",
        ] {
            assert!(index.contains(needle), "missing {needle:?} in:\n{index}");
        }
        let show = view("Show.svelte");
        for needle in [
            "import { can, navigate, toast } from \"@elyra/runtime\";",
            "{#if record.can?.update ?? $can(\"customers.update\")}<Button variant=\"primary\"",
            "{#if record.can?.delete ?? $can(\"customers.delete\")}<Button variant=\"danger\"",
        ] {
            assert!(show.contains(needle), "missing {needle:?} in:\n{show}");
        }
        // Without abilities, or without a backend, nothing is hidden.
        let (plain, _) = render_with(
            &customer(),
            &names("Customer"),
            "../../bindings",
            false,
            Some("/api/customers"),
            false,
            false,
            false,
        );
        assert!(plain
            .iter()
            .all(|(_, text)| !text.contains("$can(") && !text.contains(" can=\"")));
    }

    /// An Invoice with a `team_id` whose Team has a resource (`view`), or not.
    fn invoice_with_team(view: bool) -> ModelInfo {
        let specs: Vec<String> = ["number:string"].iter().map(|s| s.to_string()).collect();
        let mut m = crate::resource_generate::model_from_fields(
            "Invoice",
            &specs,
            Path::new("/nowhere/src"),
        )
        .unwrap();
        m.editable.push(Field {
            name: "team_id".into(),
            column: "team_id".into(),
            kind: Kind::Int,
            nullable: true,
            ty: "i64".into(),
            format: Format::Reference,
            unique: false,
            index: false,
            default: None,
            references: Some(crate::make_resource::Reference {
                model: "Team".into(),
                module: "crate::resources::team".into(),
                table: "teams".into(),
                pk: "id".into(),
                mirror: None,
                view: view.then(|| ParentView {
                    plural: "teams".into(),
                    label: "name".into(),
                }),
            }),
            due: false,
            stages: Vec::new(),
        });
        m
    }

    #[test]
    fn a_reference_with_a_resource_is_picked_and_linked() {
        let (files, _) = render(
            &invoice_with_team(true),
            &names("Invoice"),
            "../../bindings",
            false,
            None,
        );
        let view = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let form = view("Form.svelte");
        for needle in [
            "import { Button, Callout, Card, Combobox, Field, Form, Input } from \"@elyra/ui\";",
            "team_id: (search) => api.teams_index({ search, per_page: 20 }),",
            "<Combobox bind:value={form.team_id} bind:label={names.team_id} options={parents.team_id} optionValue=\"id\" optionLabel=\"name\" />",
            "names = { team_id: record.team_id == null ? \"\" : `#${record.team_id}` };",
            "let names = $state({ team_id: \"\" });",
            "if (record.team_id != null)\n          api.teams_show(record.team_id).then((p) => (names.team_id = p.name)).catch(() => {});",
            "team_id: number(form.team_id),",
        ] {
            assert!(form.contains(needle), "missing {needle:?} in:\n{form}");
        }
        assert!(
            !form.contains("bind:value={form.team_id} />"),
            "no number input for it"
        );
        // With only the reference, the form needs no Input at all.
        let mut only = invoice_with_team(true);
        only.editable.retain(|f| f.name == "team_id");
        let (files, _) = render(&only, &names("Invoice"), "../../bindings", false, None);
        let form = &files.iter().find(|(f, _)| f == "Form.svelte").unwrap().1;
        assert!(
            form.contains(
                "import { Button, Callout, Card, Combobox, Field, Form } from \"@elyra/ui\";"
            ),
            "{form}"
        );
        // The list shows its name, and with --inline picks it by searching (RFC 0082).
        let list = view("Index.svelte");
        for needle in [
            "{ key: \"team_id\", label: \"Team id\", filter: \"ref\", groupable: true, ref: { search: (search) => api.teams_index({ search, per_page: 20 }), find: (id) => api.teams_show(id), value: \"id\", label: \"name\" } },",
            "{#snippet cell(row, col, text)}",
            "{:else if col.key === \"team_id\"}{text}\n",
        ] {
            assert!(list.contains(needle), "missing {needle:?} in:\n{list}");
        }
        let (inline, _) = render_with(
            &invoice_with_team(true),
            &names("Invoice"),
            "../../bindings",
            false,
            None,
            false,
            false,
            true,
        );
        let inline = &inline.iter().find(|(f, _)| f == "Index.svelte").unwrap().1;
        assert!(
            inline.contains("label: \"name\" }, edit: \"ref\" },"),
            "{inline}"
        );
        let show = view("Show.svelte");
        for needle in [
            "import { href, navigate, toast } from \"@elyra/runtime\";",
            "let names = $state({});",
            "const team_id = $derived(error ? null : (record?.team_id ?? null));",
            "    if (team_id === null) return;\n    return live.teams_show(team_id).subscribe((s) => (names.team_id = s.value?.name));",
            "{#if record.team_id == null}—{:else}<a href={href(`/teams/${record.team_id}`)}>{names.team_id ?? `#${record.team_id}`}</a>{/if}",
        ] {
            assert!(show.contains(needle), "missing {needle:?} in:\n{show}");
        }
    }

    #[test]
    fn a_reference_without_a_resource_stays_a_number() {
        let (files, _) = render(
            &invoice_with_team(false),
            &names("Invoice"),
            "../../bindings",
            false,
            None,
        );
        let view = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let form = view("Form.svelte");
        assert!(
            form.contains("<Input type=\"number\" step=\"1\" bind:value={form.team_id} />"),
            "{form}"
        );
        assert!(
            !form.contains("Combobox") && !form.contains("parents"),
            "{form}"
        );
        let list = view("Index.svelte");
        assert!(!list.contains("ref:") && !list.contains("{text}"), "{list}");
        let show = view("Show.svelte");
        assert!(
            !show.contains("names") && !show.contains("href, "),
            "{show}"
        );
    }

    #[test]
    fn a_date_is_picked_in_a_date_picker_and_kept_as_text() {
        let specs: Vec<String> = ["title:string", "due:date", "born:date?", "notes:text?"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let m =
            crate::resource_generate::model_from_fields("Task", &specs, Path::new("/nowhere/src"))
                .unwrap();
        let (files, _) = render(&m, &names("Task"), "../../bindings", false, None);
        let form = &files.iter().find(|(f, _)| f == "Form.svelte").unwrap().1;
        for needle in [
            "import { Button, Callout, Card, DatePicker, Field, Form, Input, Textarea } from \"@elyra/ui\";",
            // Required: none is "", so the server says it's required.
            "<Field name=\"due\" label={\"Due\"} required><DatePicker bind:value={() => form.due || null, (v) => (form.due = v ?? \"\")} /></Field>",
            "<Field name=\"born\" label={\"Born\"}><DatePicker bind:value={() => form.born || null, (v) => (form.born = v ?? \"\")} /></Field>",
            // …and an optional one goes as null, as text does.
            "born: form.born === \"\" ? null : form.born,",
        ] {
            assert!(form.contains(needle), "{needle}\n---\n{form}");
        }
        assert!(!form.contains("type=\"date\""), "{form}");

        // Only dates: no Input to import.
        let specs: Vec<String> = vec!["due:date".into()];
        let m =
            crate::resource_generate::model_from_fields("Task", &specs, Path::new("/nowhere/src"))
                .unwrap();
        let (files, _) = render(&m, &names("Task"), "../../bindings", false, None);
        let form = &files.iter().find(|(f, _)| f == "Form.svelte").unwrap().1;
        assert!(
            form.contains(
                "import { Button, Callout, Card, DatePicker, Field, Form } from \"@elyra/ui\";"
            ),
            "{form}"
        );
    }

    #[test]
    fn a_file_field_has_a_picker_and_a_download() {
        let specs: Vec<String> = ["number:string", "pdf:file?", "receipt:file?"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let m = crate::resource_generate::model_from_fields(
            "Invoice",
            &specs,
            Path::new("/nowhere/src"),
        )
        .unwrap();
        let (files, _) = render(
            &m,
            &names("Invoice"),
            "../../bindings",
            false,
            Some("/api/invoices"),
        );
        let view = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let form = view("Form.svelte");
        for needle in [
            "import { Button, Callout, Card, Field, FileField, Form, Input } from \"@elyra/ui\";",
            "let files = $state({ pdf: null, receipt: null });",
            "<Field name=\"pdf\" label={\"Pdf\"}><FileField bind:file={files.pdf} current={current.pdf} acceptsDrop /></Field>",
            "<Field name=\"receipt\" label={\"Receipt\"}><FileField bind:file={files.receipt} current={current.receipt} /></Field>",
            "await api.invoices_store(input, files.pdf ?? null, files.receipt ?? null)",
            "await api.invoices_update(id, input, files.pdf ?? null, files.receipt ?? null)",
            "current = { pdf: record.pdf, receipt: record.receipt };",
        ] {
            assert!(form.contains(needle), "missing {needle:?} in:\n{form}");
        }
        assert!(!form.contains("form.pdf"), "a file isn't in the JSON input");
        let show = view("Show.svelte");
        for needle in [
            "import { dialog, navigate, toast } from \"@elyra/runtime\";",
            "const downloads = { pdf: api.invoices_pdf, receipt: api.invoices_receipt };",
            "onclick={() => download(\"pdf\")}",
            "dialog.save({ defaultName: record[field] ?? undefined })",
        ] {
            assert!(show.contains(needle), "missing {needle:?} in:\n{show}");
        }
    }

    #[test]
    fn views_over_the_backend_work_offline() {
        let (files, labels) = render(
            &customer(),
            &names("Customer"),
            "../../bindings",
            false,
            Some("/api/customers"),
        );
        let view = |name: &str| &files.iter().find(|(f, _)| f == name).unwrap().1;
        let index = view("Index.svelte");
        for needle in [
            "import { connection, href, navigate, outbox, route, toast } from \"@elyra/runtime\";",
            "import { Button, Callout, Empty, Table } from \"@elyra/ui\";",
            "<Callout>Offline",
            "<Button size=\"sm\" href={fixPath(w)}>Fix</Button>",
            "const API = \"/api/customers\";",
            "{#if $connection.state === \"offline\"}",
            "outbox.keepMine(w.id)",
            "outbox.takeTheirs(w.id)",
            "outbox.discard(w.id)",
            "if (e?.kind === \"queued\")",
            "{waiting.length} change(s) waiting to be sent",
        ] {
            assert!(index.contains(needle), "missing {needle:?} in:\n{index}");
        }
        let form = view("Form.svelte");
        for needle in [
            "let { params = {}, query = {} } = $props();",
            "const write = $derived(query.write ? Number(query.write) : null);",
            "form = fromRecord({ ...blank(), ...w.body });",
            "errors = w.errors ?? {};",
            "await outbox.retry(write, input);",
            "if (e?.kind === \"queued\") {",
        ] {
            assert!(form.contains(needle), "missing {needle:?} in:\n{form}");
        }
        assert!(view("Show.svelte").contains("if (e?.kind === \"queued\") {"));
        assert!(labels.iter().any(|(k, _)| k == "keep_mine"));

        // A local resource has none of it.
        let (local, _) = render(
            &customer(),
            &names("Customer"),
            "../../bindings",
            false,
            None,
        );
        assert!(local
            .iter()
            .all(|(_, text)| !text.contains("outbox") && !text.contains("queued")));
    }
}
