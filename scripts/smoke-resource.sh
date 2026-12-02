#!/usr/bin/env bash
# Smoke test for `rata make:resource` (RFC 0001): takes a freshly scaffolded
# project (`rata new <name> --elyra <checkout>/framework`) through the whole
# resource workflow, and fails on the first thing a user would trip over.
#
#   scripts/smoke-resource.sh <project-dir> <rata-binary>
#
# 1. Without the prerequisites it refuses, and writes nothing.
# 2. `--generate` a Team, then a Customer with every field type that references it.
# 3. Wire main.rs the way rata's hint says; after that, no hint is left.
# 4. The generated Rust: `cargo test`, `clippy -D warnings`, `cargo fmt --check`.
# 5. Migrate (`rata migrate`, through the app: the migrations are Rust), seed,
#    and roll back a real SQLite database.
# 6. A resource over the Laravel backend (`--backend`, RFC 0005; its list
#    edited in place, `--inline`, RFC 0078): its
#    generated tests against an `HttpFake` and a `PusherFake` (RFC 0006) and
#    offline (RFC 0007), main.rs wired to follow its channel and to work
#    offline, clippy and fmt. Then `make:notifications` (RFC 0008), wired,
#    and `make:activity` (RFC 0090) over the team's history and comments
#    (RFC 0093), `make:inbox` (RFC 0099) over the invoices, and
#    `make:away` (RFC 0105).
# 7. `rata codegen`, then the frontend build.
# 8. The views in headless Chrome against a fake backend (scripts/smoke/harness.js).
#    Skipped when no Chrome is found, unless SMOKE_REQUIRE_BROWSER=1 (CI).
set -euo pipefail

app="$(cd "$1" && pwd)"
rata="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
here="$(cd "$(dirname "$0")" && pwd)"
name="$(basename "$app")"
cd "$app"
# The app's binary, wherever cargo builds it.
bin="${CARGO_TARGET_DIR:-$app/target}/debug/$name"

step() { printf '\n==> %s\n' "$*"; }
fail() { printf 'smoke: %s\n' "$*" >&2; exit 1; }

TEAM=(name:string:unique)
CUSTOMER=(name:string email:email:unique 'phone:string?' 'bio:text?' active:bool=true
  credit:float=0 visits:integer:index 'born:date?' 'meta:json?' team_id:references:Team)

step "prerequisites are checked before anything is written"
if "$rata" make:resource Team --generate "${TEAM[@]}" >out.txt 2>&1; then
  fail "make:resource succeeded without the database feature"
fi
grep -q 'features = \["database"\]' out.txt || fail "no database hint: $(cat out.txt)"
grep -q 'serde_json' out.txt || fail "no serde_json hint: $(cat out.txt)"
[ ! -e src/resources/team ] || fail "files were written despite the refusal"

step "add them"
python3 - <<'PY'
import pathlib, re
p = pathlib.Path("Cargo.toml")
s = p.read_text()
s = re.sub(r'^elyra = \{ (.*) \}$', r'elyra = { \1, features = ["database", "backend", "system"] }', s, count=1, flags=re.M)
s += 'serde_json = "1"\n\n[dev-dependencies]\ntokio = { version = "1", features = ["macros", "rt-multi-thread"] }\n'
p.write_text(s)
PY

step "generate Team and Customer"
# A team's writes are kept (RFC 0089, --history).
"$rata" make:resource Team --history --comments --remind --generate "${TEAM[@]}"
grep -q 'timestamps, history' src/resources/team/model.rs || fail "the team's model doesn't keep its history"
grep -q 'pub async fn teams_history' src/resources/team/commands.rs || fail "no teams_history command"
grep -q 'pub async fn teams_put_back_batch' src/resources/team/commands.rs || fail "no teams_put_back_batch command (RFC 0091)"
grep -q 'history, comments' src/resources/team/model.rs || fail "the team's model has no comments (RFC 0092)"
grep -q 'pub async fn teams_comment_delete' src/resources/team/commands.rs || fail "no teams_comment_delete command (RFC 0092)"
grep -q 'Spinner, Tabs }' app/src/resources/teams/Show.svelte || fail "the team's history and comments aren't one card's tabs (RFC 0093)"
grep -q 'comments, reminders)\]' src/resources/team/model.rs || fail "the team's model has no reminders (RFC 0095)"
grep -q 'pub async fn teams_remind(' src/resources/team/commands.rs || fail "no teams_remind command (RFC 0095)"
grep -q '<Remind of={() => api.teams_reminders(id)}' app/src/resources/teams/Show.svelte || fail "the team's header has no Remind (RFC 0095)"
"$rata" make:resource Customer --generate "${CUSTOMER[@]}" | tee out.txt
grep -q 'mod resources;' out.txt || fail "no wiring hint for main.rs"
if "$rata" make:resource Customer --generate name:string >out.txt 2>&1; then
  fail "a second --generate overwrote the model without --force"
fi

step "wire main.rs as the hint says"
python3 - <<'PY'
import pathlib
p = pathlib.Path("src/main.rs")
s = p.read_text()
s = s.replace("use elyra::", "mod resources;\n\nuse elyra::", 1)
s = s.replace(
    "        .commands(commands![",
    "        .commands(resources::commands())\n"
    "        .migrations(resources::migrations())\n"
    "        .seeders(resources::seeders())\n"
    "        .allow_abilities(resources::abilities())\n"
    # RFC 0095: the reminders told by the OS.
    "        .provider(elyra::RemindersProvider::new())\n"
    "        .commands(commands![",
    1,
)
p.write_text(s)
PY
"$rata" resources:sync | tee out.txt
if grep -q 'once' out.txt; then fail "wiring still incomplete: $(cat out.txt)"; fi

step "the generated Rust"
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check

step "migrate, seed and roll back SQLite"
db="$(mktemp -d)/smoke.db"
export DATABASE_URL="sqlite://$db?mode=rwc"
cargo build
"$rata" migrate | tee out.txt
grep -q "migrated" out.txt || { echo "smoke: rata migrate applied nothing"; exit 1; }
ELYRA_SEED=1 "$bin"
python3 - "$db" <<'PY'
import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
count = lambda t: db.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
teams, customers = count("teams"), count("customers")
assert (teams, customers) == (20, 20), f"teams={teams} customers={customers}"
orphans = db.execute(
    "SELECT COUNT(*) FROM customers WHERE team_id NOT IN (SELECT id FROM teams)"
).fetchone()[0]
assert orphans == 0, f"{orphans} customers point at no team"
print(f"seeded {teams} teams and {customers} customers")
PY
"$rata" migrate:rollback
python3 - "$db" <<'PY'
import sqlite3, sys
tables = {r[0] for r in sqlite3.connect(sys.argv[1]).execute("SELECT name FROM sqlite_master WHERE type='table'")}
assert not tables & {"teams", "customers"}, f"left behind: {tables}"
print("rolled back")
PY
unset DATABASE_URL

step "a resource over the Laravel backend"
if "$rata" make:resource Note --generate 'doc:file' >out.txt 2>&1; then
  fail "a file field was accepted without --backend"
fi
grep -q 'use it with `--backend' out.txt || fail "no reason for refusing the file field: $(cat out.txt)"
if "$rata" make:resource Note --generate 'owner_id:user' >out.txt 2>&1; then
  fail "a person field was accepted without --backend (RFC 0096)"
fi
grep -q 'a person on the Laravel backend' out.txt || fail "no reason for refusing the person field: $(cat out.txt)"
if "$rata" make:resource Note --generate 'queue_id:team' >out.txt 2>&1; then
  fail "a team field was accepted without --backend (RFC 0102)"
fi
grep -q 'a team on the Laravel backend' out.txt || fail "no reason for refusing the team field: $(cat out.txt)"
if "$rata" make:resource Note --generate 'due_on:due' >out.txt 2>&1; then
  fail "a due field was accepted without --backend (RFC 0106)"
fi
grep -q 'a deadline on the Laravel backend' out.txt || fail "no reason for refusing the due field: $(cat out.txt)"
if "$rata" make:resource Note --generate 'status:stage(draft,sent)' >out.txt 2>&1; then
  fail "a stage field was accepted without --backend (RFC 0107)"
fi
grep -q "a record's stage on the Laravel backend" out.txt || fail "no reason for refusing the stage field: $(cat out.txt)"
"$rata" make:resource Invoice --backend /api/invoices --presence --inline --history --comments --watch --remind --approval --generate number:string handler_id:user? queue_id:team? total:float \
  'paid:bool=false' 'due:due?' 'pdf:file?' | tee out.txt
grep -q "apiResource('invoices'" out.txt || fail "no Laravel-side hint: $(cat out.txt)"
grep -q "Route::elyraWatchers(\['invoices'" out.txt || fail "no watchers hint (RFC 0094): $(cat out.txt)"
grep -q 'pub async fn invoices_watch(' src/resources/invoice/commands.rs || fail "no invoices_watch command (RFC 0094)"
grep -q '<Watch of={() => api.invoices_watching(id)}' app/src/resources/invoices/Show.svelte || fail "the invoice's header has no Watch (RFC 0094)"
grep -q "Route::elyraReminders(\['invoices'" out.txt || fail "no reminders hint (RFC 0095): $(cat out.txt)"
grep -q '.patch(format!("/api/elyra/reminders/{reminder}"))' src/resources/invoice/commands.rs || fail "the invoice's reminder isn't done at the package's route (RFC 0095)"
grep -q "protected \$assignees = \['handler_id'\];" out.txt || fail "no person hint (RFC 0096): $(cat out.txt)"
grep -q 'pub async fn invoices_people(' src/resources/invoice/commands.rs || fail "no invoices_people command (RFC 0096)"
grep -q "Route::elyraApprovals(\['invoices'" out.txt || fail "no approvals hint (RFC 0097): $(cat out.txt)"
grep -q 'pub async fn invoices_approve(' src/resources/invoice/commands.rs || fail "no invoices_approve command (RFC 0097)"
grep -q 'invoices_approve::run(ctx, notice.record_id()?)' src/resources/invoice/commands.rs || fail "no Approve in the invoices' notices (RFC 0103)"
grep -qF '.notification_actions(resources::invoice::invoices_notices(' out.txt || fail "no notices hint (RFC 0103): $(cat out.txt)"
grep -q 'onapprove={() => api.invoices_approve(id)}' app/src/resources/invoices/Show.svelte || fail "the invoice has no Approval card (RFC 0097)"
grep -q 'onclick={toggleMine}' app/src/resources/invoices/Index.svelte || fail "the invoices have no Assigned to me (RFC 0096)"
grep -q 'onclick={toggleWaitingForMe}' app/src/resources/invoices/Index.svelte || fail "the invoices have no Waiting for me (RFC 0098)"
grep -qF '<ApprovalBadge approval={$list.value?.approvals?.[row.id] ?? null} />' app/src/resources/invoices/Index.svelte || fail "the invoices' rows have no approval badge (RFC 0098)"
grep -q "'approval' => 'approval'" out.txt || fail "no approval filter in the list hint (RFC 0098): $(cat out.txt)"
grep -q 'pub approval: Option<Vec<String>>,' src/resources/invoice/commands.rs || fail "the invoices' query doesn't send the approval filter (RFC 0098)"
grep -q 'pub async fn invoices_approve_many(' src/resources/invoice/commands.rs || fail "no invoices_approve_many command (RFC 0100)"
grep -q 'let people: Vec<String> = std::iter::once(person).chain(then).collect();' src/resources/invoice/commands.rs || fail "the invoices' approval can't be asked in steps (RFC 0101)"
grep -qF 'onask={(person, note, then) => api.invoices_ask_approval(id, person, note, then)}' app/src/resources/invoices/Show.svelte || fail "the invoice's Approval card doesn't ask in steps (RFC 0101)"
grep -qF '<ApproveMany {ids} onapprove={(ids) => api.invoices_approve_many(ids)}' app/src/resources/invoices/Index.svelte || fail "the invoices can't be approved many at once (RFC 0100)"
grep -q '<Person person={record.handler_id' app/src/resources/invoices/Show.svelte || fail "the invoice's handler isn't a Person (RFC 0096)"
grep -q 'pub async fn invoices_take(' src/resources/invoice/commands.rs || fail "no invoices_take command (RFC 0102)"
grep -qF '<TakeIt can={record.queue_id != null && !record.handler_id} ontake={() => api.invoices_take(id)} />' app/src/resources/invoices/Show.svelte || fail "the invoice can't be taken from its team (RFC 0102)"
grep -q "protected \$teamFields = \['queue_id'\];" out.txt || fail "no team hint (RFC 0102): $(cat out.txt)"
grep -q "protected \$dueField = 'due';" out.txt || fail "no due hint (RFC 0106): $(cat out.txt)"
grep -q "'due' => 'due'" out.txt || fail "no due filter in the list hint (RFC 0106): $(cat out.txt)"
grep -qF '<DueBadge due={row.due} />' app/src/resources/invoices/Index.svelte || fail "the invoices' rows have no due badge (RFC 0106)"
grep -q 'onclick={toggleOverdue}' app/src/resources/invoices/Index.svelte || fail "the invoices have no Overdue (RFC 0106)"
# A record's stage (RFC 0107): a ticket, moved by its button.
"$rata" make:resource Ticket --backend /api/tickets --board --generate title:string 'status:stage(new,open,solved)' >ticket.txt 2>&1 \
  || fail "a ticket with a stage wasn't made: $(cat ticket.txt)"
grep -q "protected \$stageField = 'status';" ticket.txt || fail "no stage hint (RFC 0107): $(cat ticket.txt)"
grep -q "Route::elyraStages(\['tickets'" ticket.txt || fail "no stage route hint (RFC 0107): $(cat ticket.txt)"
grep -q "'status' => 'stage'" ticket.txt || fail "no stage filter in the list hint (RFC 0107): $(cat ticket.txt)"
grep -qF '<StageBadge stage={row.status} />' app/src/resources/tickets/Index.svelte || fail "the tickets' rows have no stage badge (RFC 0107)"
grep -qF '<Stage of={() => api.tickets_stage(id)} onmove={(to) => api.tickets_move(id, to)} />' app/src/resources/tickets/Show.svelte || fail "the ticket can't be moved on (RFC 0107)"
grep -q 'pub async fn tickets_move(' src/resources/ticket/commands.rs || fail "no tickets_move command (RFC 0107)"
# The board (RFC 0108): the tickets by their stages, at /tickets/board.
grep -q "'board' => 'stage'," ticket.txt || fail "no board in the list hint (RFC 0108): $(cat ticket.txt)"
grep -q 'pub async fn tickets_board(' src/resources/ticket/commands.rs || fail "no tickets_board command (RFC 0108)"
grep -qF '"/tickets/board": () => import("./Index.svelte"),' app/src/resources/tickets/index.js || fail "no board route (RFC 0108)"
grep -qF 'onmove={(r, to) => api.tickets_move(r.id, to)}' app/src/resources/tickets/Index.svelte || fail "the tickets' board doesn't move a card (RFC 0108)"
# Their times in stage (RFC 0110), at /tickets/board/times.
grep -q 'pub async fn tickets_stage_times(' src/resources/ticket/commands.rs || fail "no tickets_stage_times command (RFC 0110)"
grep -qF '"/tickets/board/times": () => import("./Index.svelte"),' app/src/resources/tickets/index.js || fail "no times route (RFC 0110)"
grep -qF '<StageTimes times={$times?.value ?? null} />' app/src/resources/tickets/Index.svelte || fail "the tickets' times aren't shown (RFC 0110)"
grep -q 'ElyraBackend::stages()' ticket.txt || fail "no stages() hint (RFC 0110): $(cat ticket.txt)"
[ ! -e src/resources/invoice/migration.rs ] || fail "a backend resource got a migration"
grep -q '.backend(elyra::Backend::new(url))' out.txt || fail "no .backend() wiring hint"
grep -q "new PrivateChannel('invoices')" out.txt || fail "no broadcasting snippet: $(cat out.txt)"
grep -q '.follow_all(resources::follows())' out.txt || fail "no .follow_all() wiring hint"
grep -q 'Idempotent' out.txt || fail "no idempotency middleware: $(cat out.txt)"
grep -q '.listen(resources::outbox_sent)' out.txt || fail "no offline wiring hint"
grep -q 'const queued = \$derived(\$outbox.filter' app/src/resources/invoices/Show.svelte || fail "the invoice's comments don't show the outbox (RFC 0093)"
grep -A2 -F '.post(format!("{PATH}/{id}/comments"))' src/resources/invoice/commands.rs | grep -qF '.queue_offline()' || fail "the invoice's comments don't wait offline (RFC 0093)"
grep -q "Storage::download(\$invoice->pdf_path" out.txt || fail "no file download route: $(cat out.txt)"
[ ! -e app/src/resources/FileField.svelte ] || fail "a FileField.svelte was written: the form uses @elyra/ui's"
grep -q 'pub async fn invoices_pdf' src/resources/invoice/commands.rs || fail "no download command"
grep -Eq '<Field name="pdf" label=.*><FileField bind:file=\{files\.pdf\}' app/src/resources/invoices/Form.svelte || fail "the form has no file field"
grep -q 'FileField, Form' app/src/resources/invoices/Form.svelte || fail "the form doesn't import @elyra/ui's FileField"
grep -q 'Route::elyraAbilities()' out.txt || fail "no abilities hint: $(cat out.txt)"
grep -q '\$can("invoices.delete")' app/src/resources/invoices/Index.svelte || fail "the list doesn't hide what the user can't do"
# --inline (RFC 0078): the list's cells edited through the update command, as the user may.
grep -qF 'oneditrow={edit}' app/src/resources/invoices/Index.svelte || fail "the list isn't edited in place"
grep -qF 'editable={(row) => row.can?.update ?? $can("invoices.update")}' app/src/resources/invoices/Index.svelte || fail "the list's editing doesn't ask the ability"
grep -Eq 'key: "total", label: .*, edit: "number" \}' app/src/resources/invoices/Index.svelte || fail "the total isn't edited in the list"
# A new row (RFC 0081): made through the store command, as the user may.
grep -qF 'creatable={$can("invoices.create")}' app/src/resources/invoices/Index.svelte || fail "the list's new row doesn't ask the ability"
grep -qF 'api.invoices_store({ ...blankInput(), ...values }' app/src/resources/invoices/Index.svelte || fail "the list's new row isn't the store command"
grep -qF '.presence(["invoices.*"])' out.txt || fail "no presence wiring hint: $(cat out.txt)"
grep -qF "Broadcast::channel('invoices.{id}'" out.txt || fail "no presence channel rule: $(cat out.txt)"
grep -qF '<Presence channel={`invoices.${id}`} />' app/src/resources/invoices/Show.svelte || fail "the detail view doesn't show who else is there"
grep -qF '{#if id !== null}<Presence channel={`invoices.${id}`} editing={changed} />{/if}' app/src/resources/invoices/Form.svelte || fail "the edit form doesn't show who else is there, or say it's being edited"
python3 - <<'PY'
import pathlib
p = pathlib.Path("src/main.rs")
s = p.read_text()
s = s.replace(
    "        .commands(resources::commands())",
    "        .backend(\n"
    "            elyra::Backend::new(\"https://backend.example.test\")\n"
    "                .broadcasting(elyra::Broadcasting::pusher(\"app-key\"))\n"
    "                .follow_all(resources::follows())\n"
    "                .presence([\"invoices.*\"])\n"
    "                .offline(),\n"
    "        )\n"
    "        .listen(resources::outbox_sent)\n"
    "        .notification_actions(resources::invoice::invoices_notices(\n"
    "            elyra::notifications::NotificationActions::new(),\n"
    "        ))\n"
    "        .commands(resources::commands())",
    1,
)
p.write_text(s)
PY
"$rata" resources:sync | tee out.txt
! grep -q 'follow_all' out.txt || fail "the follows hint is still printed once wired"
! grep -q 'outbox_sent' out.txt || fail "the offline hint is still printed once wired"
cargo test invoice::
cargo clippy --all-targets -- -D warnings
cargo fmt --check

step "Laravel's notifications"
"$rata" make:notifications | tee out.txt
grep -q 'make:notifications-table' out.txt || fail "no Laravel-side hint: $(cat out.txt)"
grep -q "Route::post('/notifications/{id}/read'" out.txt || fail "no read route: $(cat out.txt)"
grep -qF '  .notifications()' out.txt || fail "no .notifications() wiring hint"
[ -f app/src/resources/notifications/Index.svelte ] || fail "no notifications page"
grep -q '"./notifications/index.js"' app/src/resources/index.js || fail "notifications not in the registry"
if "$rata" make:notifications >out.txt 2>&1; then fail "make:notifications replaced its files without --force"; fi
python3 - <<'PY'
import pathlib
p = pathlib.Path("src/main.rs")
s = p.read_text()
s = s.replace("                .offline(),\n", "                .offline()\n                .notifications(),\n", 1)
assert ".notifications()" in s, "main.rs changed shape"
p.write_text(s)
PY
"$rata" make:notifications --force | tee out.txt
! grep -qF '  .notifications()' out.txt || fail "the notifications hint is still printed once wired"
cargo clippy --all-targets -- -D warnings

step "the app's activity (RFC 0090)"
"$rata" make:activity | tee out.txt
grep -q 'over teams' out.txt || fail "the activity isn't over the team's history: $(cat out.txt)"
grep -q '("teams", Some("teams.view"))' src/resources/activity/mod.rs || fail "the activity doesn't ask teams.view"
grep -q 'pub async fn activity_comments' src/resources/activity/mod.rs || fail "the activity has no comments (RFC 0093)"
grep -q 'comments={(query) => api.activity_comments(query)}' app/src/resources/activity/Index.svelte || fail "the activity page shows no comments (RFC 0093)"
! grep -q '"invoices"' src/resources/activity/mod.rs || fail "a local activity reads a Laravel resource's lines"
grep -q '"./activity/index.js"' app/src/resources/index.js || fail "the activity not in the registry"
if "$rata" make:activity >out.txt 2>&1; then fail "make:activity replaced its files without --force"; fi

step "the user's reminders (RFC 0095)"
"$rata" make:reminders | tee out.txt
grep -q 'over teams' out.txt || fail "the reminders aren't over the team's: $(cat out.txt)"
grep -q 'reminders::mine(&db, done, 200)' src/resources/reminders/mod.rs || fail "the reminders don't read the user's own"
grep -q 'with \*Done\* and \*Snooze\*' out.txt || fail "no word of the notice's buttons (RFC 0104): $(cat out.txt)"
grep -q '"./reminders/index.js"' app/src/resources/index.js || fail "the reminders not in the registry"
grep -q 'teams: "/teams"' app/src/resources/reminders/Index.svelte || fail "a reminder doesn't link to its team"
cargo clippy --all-targets -- -D warnings
cargo fmt --check

step "the user's inbox (RFC 0099)"
if "$rata" make:inbox >out.txt 2>&1; then fail "make:inbox ran without --backend"; fi
grep -q 'over Laravel' out.txt || fail "no reason for refusing a local inbox: $(cat out.txt)"
"$rata" make:inbox --backend /api/elyra/inbox | tee out.txt
grep -q 'over invoices' out.txt || fail "the inbox isn't over the invoices: $(cat out.txt)"
grep -q "Route::elyraInbox(\['invoices' => " out.txt || fail "no inbox hint (RFC 0099): $(cat out.txt)"
grep -q '.patch(format!("/api/elyra/reminders/{id}"))' src/resources/inbox/mod.rs || fail "the inbox's reminders aren't done at the package's route"
grep -q '"./inbox/index.js"' app/src/resources/index.js || fail "the inbox not in the registry"
grep -q 'export const count = inboxCount(() => api.inbox_counts());' app/src/resources/inbox/index.js || fail "the inbox has no count for the navigation"
grep -q 'invoices: { one: "invoice" }' app/src/resources/inbox/Index.svelte || fail "the inbox doesn't name the invoices"
grep -qF 'invoices: (id) => api.invoices_approve(id),' app/src/resources/inbox/Index.svelte || fail "the inbox can't approve an invoice (RFC 0100)"
grep -qF 'invoices: (id) => api.invoices_take(id),' app/src/resources/inbox/Index.svelte || fail "the inbox can't take an invoice from its team (RFC 0102)"
cargo clippy --all-targets -- -D warnings
cargo fmt --check

step "away, and who decides in the user's place (RFC 0105)"
if "$rata" make:away >out.txt 2>&1; then fail "make:away ran without --backend"; fi
grep -q 'over Laravel' out.txt || fail "no reason for refusing a local away: $(cat out.txt)"
"$rata" make:away --backend /api/elyra/away | tee out.txt
grep -q 'Route::elyraAway();' out.txt || fail "no away hint (RFC 0105): $(cat out.txt)"
grep -q 'import AwayBanner from "./resources/away/Banner.svelte";' out.txt || fail "no word of the banner: $(cat out.txt)"
grep -q '.put("/api/elyra/away")' src/resources/away/mod.rs || fail "away isn't set at the package's route"
grep -q '.get("/api/elyra/people")' src/resources/away/mod.rs || fail "the stand-in isn't picked from the package's people"
grep -q '"./away/index.js"' app/src/resources/index.js || fail "away not in the registry"
grep -qF '<Away banner of={() => api.away()}' app/src/resources/away/Banner.svelte || fail "no banner"
cargo clippy --all-targets -- -D warnings
cargo fmt --check

step "codegen and the frontend build"
"$rata" codegen
grep -q 'customers_index(query: CustomerQuery): Promise<Page<Customer>>' app/src/bindings.ts ||
  fail "bindings lack the typed customers_index"
grep -q 'export type JsonValue' app/src/bindings.ts || fail "bindings lack JsonValue"
(cd app && npm install --no-audit --no-fund && npm run build 2>&1 | tee ../build.txt)
# A warning is a word: an asset's hash may have the letters in it (`Checkbox-7LBWARNV.js`).
if grep -qiE '\bwarn' build.txt; then fail "the frontend build warns: $(grep -iE '\bwarn' build.txt)"; fi

step "rata make:ui copies a component into the app"
# To a file first: `grep -q` stops reading at the match, and rata writing
# the rest into the closed pipe fails the step under pipefail.
"$rata" make:ui --list >list.txt || fail "make:ui --list failed"
grep -q '  Table' list.txt || fail "make:ui --list lacks Table: $(cat list.txt)"
"$rata" make:ui Field >out.txt || fail "make:ui failed: $(cat out.txt)"
grep -q 'Copied from @elyra/ui' app/src/lib/ui/Field.svelte || fail "the copy has no header"
grep -q 'from "@elyra/ui/internal/context.js"' app/src/lib/ui/Field.svelte ||
  fail "the copy's imports don't point at the package"
if "$rata" make:ui Field >out.txt 2>&1; then fail "make:ui overwrote the app's copy"; fi
grep -q "won't overwrite" out.txt || fail "no refusal: $(cat out.txt)"

step "the views in a browser"
chrome="${CHROME:-}"
for candidate in google-chrome google-chrome-stable chromium chromium-browser \
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"; do
  [ -n "$chrome" ] && break
  if command -v "$candidate" >/dev/null 2>&1 || [ -x "$candidate" ]; then chrome="$candidate"; fi
done
if [ -z "$chrome" ]; then
  [ "${SMOKE_REQUIRE_BROWSER:-0}" = 1 ] && fail "no Chrome found (set CHROME)"
  echo "no Chrome found — skipping the browser check"
  exit 0
fi
cp "$here/smoke/harness.js" app/src/harness.js
cp "$here/smoke/UiCheck.svelte" app/src/UiCheck.svelte
cp app/src/main.js app/src/main.js.orig
{ echo 'import "./harness.js";'; cat app/src/main.js.orig; } >app/src/main.js
(cd app && npx vite build --outDir dist-harness --emptyOutDir >/dev/null)
mv app/src/main.js.orig app/src/main.js
rm app/src/harness.js app/src/UiCheck.svelte

port=$((20000 + RANDOM % 20000))
# `python3 -m http.server` listens with a backlog of 5: Chrome opens up to six
# connections for a page's chunks at once, and one refused is Vite's
# "Unable to preload CSS", a smoke failure now and then. A backlog of 128
# takes them all.
(cd app/dist-harness && exec python3 -c '
import functools, http.server, sys
class Server(http.server.ThreadingHTTPServer):
    request_queue_size = 128
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=".")
Server(("127.0.0.1", int(sys.argv[1])), handler).serve_forever()
' "$port" >/dev/null 2>&1) &
server=$!
trap 'kill $server 2>/dev/null || true' EXIT
# Listening before Chrome asks.
for _ in $(seq 1 50); do
  (echo >"/dev/tcp/127.0.0.1/$port") 2>/dev/null && break
  sleep 0.1
done
profile="$(mktemp -d)"
# Chrome can linger after dumping the DOM (the fake event long-poll is still
# open), so it gets a hard deadline; the DOM it wrote is what's checked.
perl -e 'alarm shift; exec @ARGV' 150 "$chrome" --headless=new --no-sandbox --disable-gpu --disable-dev-shm-usage \
  --use-mock-keychain --password-store=basic --user-data-dir="$profile" \
  --virtual-time-budget=60000 --dump-dom "http://127.0.0.1:$port/" >dom.html 2>/dev/null || true
python3 - <<'PY'
import html, re, sys
dom = open("dom.html", encoding="utf-8").read()
m = re.search(r'<pre id="harness">(.*?)</pre>', dom, re.S)
if not m:
    sys.exit("smoke: the browser scenario never finished:\n" + dom[:2000])
lines = html.unescape(m.group(1)).splitlines()
print("\n".join(lines))
failed = [l for l in lines if l.startswith("FAIL")]
if failed or not lines:
    sys.exit(f"smoke: {len(failed)} browser check(s) failed")
print(f"{len(lines)} browser checks passed")
PY
