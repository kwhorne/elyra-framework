//! Codegen contract test: the generated `bindings.ts` shape is locked here so
//! CI catches drift without needing a window or a frontend build.

use elyra::{codegen, command, commands, CommandRegistry, Ctx};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, specta::Type)]
struct Info {
    name: String,
    count: u32,
}

#[command]
async fn hello(_ctx: Ctx, who: String) -> String {
    who
}

#[command]
async fn tally(_ctx: Ctx) -> Info {
    Info {
        name: "x".into(),
        count: 1,
    }
}

#[command]
async fn sum64(_ctx: Ctx, a: i64, b: i64) -> i64 {
    a + b
}

#[test]
fn generates_typed_bindings() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![hello, tally, sum64]);

    let ts = codegen::generate(&registry).expect("codegen should succeed");

    // Runtime import + named type declaration.
    assert!(ts.contains("import { invoke } from \"@elyra/runtime\";"));
    assert!(ts.contains("export type Info"));

    // Typed facade: scalars, a named-type return, and i64 -> number (the
    // ElyraFormat numeric policy) all render correctly.
    assert!(ts.contains("hello(who: string): Promise<string>"));
    assert!(ts.contains("tally(): Promise<Info>"));
    assert!(ts.contains("sum64(a: number, b: number): Promise<number>"));

    // The call delegates to invoke with the registered command name.
    assert!(ts.contains("return invoke(\"hello\", who);"));
    assert!(ts.contains("return invoke(\"tally\");"));
}

#[derive(Serialize, Deserialize, specta::Type)]
struct Ledger {
    id: i64,
    balance: f64,
}

#[command]
async fn ledger(_ctx: Ctx) -> Ledger {
    Ledger {
        id: 1,
        balance: 2.0,
    }
}

#[test]
fn coerces_bigint_and_float_struct_fields() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![ledger]);
    let ts = codegen::generate(&registry).expect("codegen should succeed with i64 struct field");

    // The i64 field renders as `number` (no bigint error), and the f64 field as
    // `number` (not specta-typescript's `number | null`).
    assert!(ts.contains("export type Ledger"));
    assert!(ts.contains("id: number"));
    assert!(ts.contains("balance: number"));
    assert!(!ts.contains("number | null"));
}

#[derive(Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct Meta {
    created_at: i64,
}

#[derive(Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct Account {
    first_name: String,
    #[serde(flatten)]
    meta: Meta,
}

#[derive(Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Shape {
    RoundThing { radius: f64 },
    Square,
}

#[command]
async fn account(_ctx: Ctx) -> Account {
    Account {
        first_name: "a".into(),
        meta: Meta { created_at: 1 },
    }
}

#[command]
async fn shape(_ctx: Ctx) -> Shape {
    Shape::Square
}

#[test]
fn reflects_serde_container_attributes() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![account, shape]);
    let ts = codegen::generate(&registry).expect("codegen should succeed");

    // `rename_all = "camelCase"` applies to struct fields.
    assert!(ts.contains("firstName: string"));
    assert!(!ts.contains("first_name"));

    // `flatten` merges the nested struct (as a TS intersection); the renamed
    // i64 field is coerced to `number`.
    assert!(ts.contains("} & Meta"));
    assert!(ts.contains("createdAt: number"));

    // Internally tagged enum -> discriminated union with snake_case variants;
    // the f64 field is coerced to `number` (not `number | null`).
    assert!(ts.contains(r#"kind: "round_thing""#));
    assert!(ts.contains(r#"kind: "square""#));
    assert!(ts.contains("radius: number"));
    assert!(!ts.contains("number | null"));
}

// --- typed event channels + number policy -----------------------------------

#[derive(Clone, serde::Serialize, serde::Deserialize, specta::Type)]
struct Progress {
    percent: u8,
    label: String,
}

#[derive(serde::Serialize, serde::Deserialize, specta::Type)]
struct Counter {
    /// Beyond 2^53, so the number policy matters.
    total: i64,
}

#[elyra::command]
async fn ping(_ctx: elyra::Ctx) -> i64 {
    1
}

/// `ELYRA_CODEGEN_OUT` is process-global, so codegen runs must not overlap.
static CODEGEN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn bindings(app: elyra::App) -> String {
    let _guard = CODEGEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::env::temp_dir().join(format!(
        "elyra-bindings-{}-{}.ts",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::env::set_var("ELYRA_CODEGEN_OUT", &out);
    app.run().expect("codegen mode must succeed");
    std::env::remove_var("ELYRA_CODEGEN_OUT");
    let ts = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_file(out);
    ts
}

#[test]
fn emits_a_typed_event_map_and_channel_helper() {
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![ping])
            .event::<Progress>("progress")
            .event::<Counter>("counter"),
    );

    assert!(ts.contains("export type ElyraEvents = {"), "{ts}");
    assert!(ts.contains("\"progress\": Progress;"), "{ts}");
    assert!(ts.contains("\"counter\": Counter;"), "{ts}");
    assert!(ts.contains("export type ElyraEventName = keyof ElyraEvents;"));
    // The narrowed helper delegates to the runtime's untyped channel.
    assert!(ts.contains("export function channel<K extends ElyraEventName>"));
    assert!(ts.contains("channel as rawChannel"));
    // The payload interfaces themselves are exported.
    assert!(ts.contains("percent: number"));
}

#[test]
fn a_broadcast_event_is_typed_like_a_declared_one() {
    // `App::broadcast` = forward the domain event + declare the channel type.
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![ping])
            .broadcast::<Progress>("progress"),
    );
    assert!(ts.contains("\"progress\": Progress;"), "{ts}");
    assert!(ts.contains("percent: number"), "{ts}");
}

#[test]
fn a_translation_catalog_types_t_and_tc() {
    let catalog = elyra::i18n::Translator::new("en").add_json(
        "en",
        r#"{ "welcome": "Hello, :name!", "files": "{1} One file|[2,*] :count files in :dir",
             "nav": { "home": "Home" }, "at": "Meeting at 10:30" }"#,
    );
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![ping])
            .provider(elyra::i18n::I18nProvider::with_translator(catalog)),
    );
    assert!(ts.contains("t as rawT, tc as rawTc"), "{ts}");
    assert!(ts.contains("export type Translations = {"), "{ts}");
    assert!(
        ts.contains("\"welcome\": { name: string | number };"),
        "{ts}"
    );
    assert!(
        ts.contains("\"files\": { count: string | number; dir: string | number };"),
        "{ts}"
    );
    assert!(ts.contains("\"nav.home\": {};"), "{ts}");
    assert!(
        ts.contains("\"at\": {};"),
        "a time is not a placeholder: {ts}"
    );
    assert!(ts.contains("export type TranslationKey = keyof Translations;"));
    assert!(ts.contains("export const t = rawT as unknown as"));
    assert!(ts.contains("export function choice<K extends TranslationKey>("));
}

#[test]
fn without_registered_events_nothing_extra_is_emitted() {
    let ts = bindings(elyra::App::new().commands(elyra::commands![ping]));
    assert!(!ts.contains("ElyraEvents"));
    assert!(!ts.contains("rawChannel"));
    assert!(ts.contains("export const api = {"));
}

#[test]
fn the_bigint_policy_widens_64_bit_integers() {
    let numbers = bindings(
        elyra::App::new()
            .commands(elyra::commands![ping])
            .event::<Counter>("counter"),
    );
    assert!(numbers.contains("total: number"), "{numbers}");

    let bigints = bindings(
        elyra::App::new()
            .commands(elyra::commands![ping])
            .event::<Counter>("counter")
            .codegen_bigint(),
    );
    assert!(bigints.contains("total: bigint"), "{bigints}");
}

#[cfg(feature = "database")]
#[command]
async fn ledger_page(_ctx: Ctx) -> elyra::db::model::Page<Ledger> {
    elyra::db::model::Page::new(vec![], 0, 25, 1, 1)
}

#[cfg(feature = "database")]
#[test]
fn a_page_is_a_generic_type() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![ledger_page]);
    let ts = codegen::generate(&registry).expect("codegen should succeed with Page<T>");
    // One generic declaration, instantiated at the call site.
    assert!(ts.contains("export type Page<M> = {"), "{ts}");
    assert!(ts.contains("data: M[],"));
    assert!(ts.contains("last_page: number,"));
    assert!(ts.contains("ledger_page(): Promise<Page<Ledger>>"));
}

#[derive(Serialize, Deserialize, specta::Type)]
struct Document {
    id: i64,
    meta: Option<serde_json::Value>,
}

#[command]
async fn document(_ctx: Ctx) -> Document {
    Document { id: 1, meta: None }
}

#[test]
fn a_json_value_field_is_typed() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![document]);
    let ts = codegen::generate(&registry).expect("serde_json::Value should export");
    // specta can only inline `Value`, and won't (it's recursive): codegen names
    // it `JsonValue` and declares it once.
    assert!(ts.contains("meta: JsonValue | null"), "{ts}");
    assert_eq!(ts.matches("export type JsonValue =").count(), 1, "{ts}");
    assert!(ts.contains("JsonValue[] | { [key: string]: JsonValue }"));
    assert!(!ts.contains("bigint"));
}

#[command(live)]
async fn ledger_live(_ctx: Ctx, id: i64) -> Ledger {
    Ledger { id, balance: 0.0 }
}

#[test]
fn a_live_command_gets_a_typed_store() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![ledger_live, hello]);
    let ts = codegen::generate(&registry).expect("codegen should succeed");
    assert!(
        ts.contains("import { invoke, live as rawLive, type LiveStore } from \"@elyra/runtime\";"),
        "{ts}"
    );
    assert!(ts.contains("export const live = {"));
    assert!(ts.contains("ledger_live(id: number): LiveStore<Ledger> {"));
    assert!(ts.contains("return rawLive<Ledger>(\"ledger_live\", id);"));
    // Still an ordinary call too; a non-live command gets no live entry.
    assert!(ts.contains("ledger_live(id: number): Promise<Ledger>"));
    let live = &ts[ts.find("export const live").unwrap()..];
    assert!(!live.contains("hello("));

    let mut plain = CommandRegistry::new();
    plain.extend(commands![hello]);
    let ts = codegen::generate(&plain).unwrap();
    assert!(!ts.contains("rawLive") && !ts.contains("export const live"));
}

#[command]
async fn attach(_ctx: elyra::Ctx, file: elyra::files::ChosenFile) -> String {
    file.name().to_owned()
}

#[command]
async fn attach_maybe(
    _ctx: elyra::Ctx,
    file: Option<elyra::files::ChosenFile>,
    info: Option<Info>,
) -> bool {
    file.is_some() && info.is_some()
}

#[test]
fn an_optional_named_type_is_named_or_null() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![attach_maybe]);
    let ts = codegen::generate(&registry).expect("codegen should succeed");
    assert!(ts.contains("file: ChosenFile | null"), "{ts}");
    assert!(ts.contains("info: Info | null"), "{ts}");
}

#[test]
fn a_chosen_file_is_typed_for_the_frontend() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![attach]);
    let ts = codegen::generate(&registry).expect("codegen should succeed");
    assert!(ts.contains("export type ChosenFile"), "{ts}");
    assert!(ts.contains("kind: FileChoice"), "{ts}");
    assert!(ts.contains("export type FileChoice"), "{ts}");
    for kind in ["\"open\"", "\"save\"", "\"folder\""] {
        assert!(ts.contains(kind), "{kind}: {ts}");
    }
    assert!(ts.contains("file: ChosenFile"), "{ts}");
}

// A command's docs in `bindings.ts` (RFC 0025): the doc comment, the
// ability and live, above `api.*` and `live.*`.

/// Archive a customer: hidden from the lists, kept for the invoices.
///
/// Undone by `customers_restore`.
#[command(can = "customers.archive")]
async fn customers_archive(_ctx: Ctx, id: i64) -> i64 {
    id
}

/// Every customer, newest first.
#[command(live, can = "customers.view")]
async fn customers_list(_ctx: Ctx) -> Vec<i64> {
    Vec::new()
}

#[command(live)]
async fn customers_count(_ctx: Ctx, active: bool) -> i64 {
    i64::from(active)
}

/// Ends a comment early: */ unless escaped.
#[command]
async fn tricky(_ctx: Ctx) {}

fn docs_bindings() -> String {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![
        customers_archive,
        customers_list,
        customers_count,
        tricky,
        hello
    ]);
    codegen::generate(&registry).expect("codegen should succeed")
}

#[test]
fn a_commands_doc_comment_and_ability_are_its_jsdoc() {
    let ts = docs_bindings();
    assert!(
        ts.contains(
            "  /**\n   * Archive a customer: hidden from the lists, kept for the invoices.\n   *\n   * Undone by `customers_restore`.\n   *\n   * @remarks Needs `customers.archive`.\n   */\n  customers_archive(id: number): Promise<number> {"
        ),
        "{ts}"
    );
}

#[test]
fn a_live_command_says_so_above_api_and_not_above_its_store() {
    let ts = docs_bindings();
    assert!(
        ts.contains(
            "  /**\n   * Every customer, newest first.\n   *\n   * @remarks Needs `customers.view`. Live: `live.customers_list()` re-runs it when the data it read changes.\n   */\n  customers_list(): Promise<number[]> {"
        ),
        "{ts}"
    );
    // Without a doc comment, the remarks alone; with arguments, `(..)`.
    assert!(
        ts.contains(
            "  /**\n   * @remarks Live: `live.customers_count(..)` re-runs it when the data it read changes.\n   */\n  customers_count(active: boolean): Promise<number> {"
        ),
        "{ts}"
    );
    // The store is the live one: its block has the doc and the ability only.
    assert!(
        ts.contains(
            "  /**\n   * Every customer, newest first.\n   *\n   * @remarks Needs `customers.view`.\n   */\n  customers_list(): LiveStore<number[]> {"
        ),
        "{ts}"
    );
    assert!(
        ts.contains(
            "export const live = {\n  customers_count(active: boolean): LiveStore<number> {"
        ),
        "a store with nothing to say has no block: {ts}"
    );
}

#[test]
fn a_command_with_nothing_to_say_has_no_block() {
    let ts = docs_bindings();
    assert!(
        ts.contains("  },\n  hello(who: string): Promise<string> {"),
        "{ts}"
    );
}

#[test]
fn a_comment_end_in_a_doc_comment_is_escaped() {
    let ts = docs_bindings();
    assert!(
        ts.contains("   * Ends a comment early: *\\/ unless escaped.\n"),
        "{ts}"
    );
}

// --- bigint all the way (RFC 0045) -------------------------------------------

#[derive(Serialize, Deserialize, specta::Type)]
struct Line {
    qty: u64,
    name: String,
    position: u32,
}

#[derive(Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind")]
enum Settled {
    Paid { at: i64 },
    Open,
}

#[derive(Serialize, Deserialize, specta::Type)]
struct Order {
    id: i64,
    note: Option<i64>,
    lines: Vec<Line>,
    per_day: std::collections::HashMap<String, i64>,
    pair: (i64, String),
    settled: Settled,
    count: i32,
    meta: serde_json::Value,
}

#[command]
async fn order_show(_ctx: Ctx, id: i64) -> Order {
    let _ = id;
    unimplemented!()
}

#[command(live)]
async fn order_live(_ctx: Ctx, id: i64) -> Order {
    let _ = id;
    unimplemented!()
}

#[command]
async fn narrow(_ctx: Ctx) -> Info {
    unimplemented!()
}

#[cfg(feature = "database")]
#[command]
async fn order_page(_ctx: Ctx) -> elyra::db::model::Page<Line> {
    unimplemented!()
}

#[test]
fn the_bigint_policy_says_where_each_result_s_wide_integers_are() {
    let app = elyra::App::new()
        .commands(elyra::commands![order_show, order_live, narrow, ping])
        .event::<Counter>("counter")
        .codegen_bigint();
    let ts = bindings(app);

    // The page is told the policy the bindings were made with.
    assert!(ts.contains("bigintPolicy(true);"), "{ts}");
    // Every wide integer, where serde puts it; not the u32, the i32 or the strings.
    let order = r#"{ "id": 1, "lines": [{ "qty": 1 }], "note": 1, "pair": { "0": 1 }, "per_day": { "*": 1 }, "settled": { "Paid": { "at": 1 }, "at": 1 } }"#;
    assert!(
        ts.contains(&format!(
            "return invoke(\"order_show\", id).then(wide<Order>({order}));"
        )),
        "{ts}"
    );
    assert!(
        ts.contains(&format!(
            "return rawLiveWith<Order>(wide<Order>({order}), \"order_live\", id);"
        )),
        "{ts}"
    );
    // A bare wide result, and one with none.
    assert!(
        ts.contains("return invoke(\"ping\").then(wide<bigint>(1));"),
        "{ts}"
    );
    assert!(ts.contains("return invoke(\"narrow\");"), "{ts}");
    // A typed channel's payload.
    assert!(ts.contains("\"counter\": { \"total\": 1 },"), "{ts}");
    // A JSON value can hold one too.
    assert!(ts.contains("number | bigint | string"), "{ts}");
}

#[cfg(feature = "database")]
#[test]
fn a_generic_type_s_shape_is_its_argument_s() {
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![order_page])
            .codegen_bigint(),
    );
    assert!(
        // A grouped page's counts (RFC 0074) are wide integers too.
        ts.contains(r#"wide<Page<Line>>({ "current_page": 1, "data": [{ "qty": 1 }], "groups": { "*": { "count": 1 } }, "last_page": 1, "per_page": 1, "total": 1 })"#),
        "{ts}"
    );
}

#[test]
fn without_the_bigint_policy_nothing_is_wrapped() {
    let ts = bindings(elyra::App::new().commands(elyra::commands![order_show, ping]));
    assert!(!ts.contains("wide"), "{ts}");
    assert!(!ts.contains("bigintPolicy"), "{ts}");
    assert!(ts.contains("return invoke(\"order_show\", id);"), "{ts}");
}

#[command]
async fn per_customer(_ctx: Ctx) -> std::collections::HashMap<i64, i64> {
    unimplemented!()
}

#[test]
fn a_map_keyed_by_wide_integers_is_keyed_by_strings_with_bigints() {
    // A TypeScript index can't be a `bigint`: the page keys such a map by the
    // key's digits. The values are widened as any other.
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![per_customer])
            .codegen_bigint(),
    );
    assert!(
        ts.contains("per_customer(): Promise<{ [key in string]: bigint }>"),
        "{ts}"
    );
    assert!(!ts.contains("key in bigint"), "{ts}");
    assert!(
        ts.contains(r#"wide<{ [key in string]: bigint }>({ "*": 1 })"#),
        "{ts}"
    );

    // Without the policy, as before.
    let ts = bindings(elyra::App::new().commands(elyra::commands![per_customer]));
    assert!(
        ts.contains("per_customer(): Promise<{ [key in number]: number }>"),
        "{ts}"
    );
}

/// A line's id: a newtype over a wide integer, as a map key (RFC 0050).
#[derive(serde::Serialize, serde::Deserialize, specta::Type, PartialEq, Eq, Hash)]
struct LineId(i64);

#[command]
async fn qty_by_line(
    _ctx: Ctx,
    by_line: std::collections::HashMap<LineId, u32>,
) -> std::collections::HashMap<LineId, u32> {
    by_line
}

#[test]
fn a_map_keyed_by_a_wide_newtype_is_keyed_by_strings_too() {
    // `LineId` is a `bigint`, which a TypeScript index can't be: the key is
    // its digits, as for a bare `i64`.
    let ts = bindings(
        elyra::App::new()
            .commands(elyra::commands![qty_by_line])
            .codegen_bigint(),
    );
    assert!(!ts.contains("key in LineId"), "{ts}");
    assert!(
        ts.contains("qty_by_line(by_line: { [key in string]: number }): Promise<{ [key in string]: number }>"),
        "{ts}"
    );
    assert!(ts.contains("export type LineId = bigint"), "{ts}");
}

#[command(live)]
async fn revenue(_ctx: Ctx) -> elyra::charts::ChartData {
    elyra::charts::ChartData::new(["Jan"]).series("Revenue", [120.0])
}

/// A chart command (RFC 0058): WireCharts' contract, typed for the page.
#[test]
fn types_a_chart_s_data() {
    let mut registry = CommandRegistry::new();
    registry.extend(commands![revenue]);
    let ts = codegen::generate(&registry).expect("codegen should succeed with ChartData");
    let block = |name: &str| {
        let start = ts
            .find(&format!("export type {name} "))
            .unwrap_or_else(|| panic!("no {name} in {ts}"));
        let end = ts[start..].find(";\n").map_or(ts.len(), |e| start + e);
        ts[start..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(
        block("Point"),
        "export type Point = number | null | { name: string; value: number } | number[]"
    );
    assert!(
        block("ChartData").contains("series: Series[]"),
        "{}",
        block("ChartData")
    );
    // Optional, as a Laravel endpoint for a scatter may leave it out.
    assert!(
        block("ChartData").contains("categories?: string[]"),
        "{}",
        block("ChartData")
    );
    assert!(
        block("Series").contains("data: Point[]"),
        "{}",
        block("Series")
    );
}
