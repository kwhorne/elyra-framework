# A Laravel backend

An Elyra app can be the desktop half of a product whose web half is Laravel,
served by [Askr](https://github.com/kwhorne/askr) or any other server. The app
signs the user in with a [Sanctum](https://laravel.com/docs/sanctum) token,
calls the same API as the web, and shows Laravel's validation messages in its
forms as if they were its own. Changes made on the web show in its windows,
it keeps working offline, and Laravel's notifications reach the desktop. The design is
[RFC 0005](proposals/0005-laravel-backend.md).

## In five lines

```toml
elyra = { …, features = ["backend"] }   # with "database" for make:resource
```

```rust
App::new().backend(Backend::new("https://crm.example.com"))

#[command(live, can = "customers.view")]
async fn customers_index(ctx: Ctx, query: CustomerQuery) -> elyra::Result<Page<Customer>> {
    Ok(ctx.get::<Backend>().get("/api/customers").query(&query).json().await?)
}
```

```svelte
<script>
  import { auth } from "@elyra/runtime";
</script>
{#if $auth.signedIn}Hi {$auth.user.name}{:else}<SignIn />{/if}
```

Or generate the whole resource, with its screens:
`rata make:resource Customer --backend /api/customers --generate name:string email:email`.

## The Laravel side

Sanctum and three routes, in `routes/api.php` (Laravel prefixes them with
`/api`, as `Backend` expects):

```bash
php artisan install:api      # Sanctum; then add `HasApiTokens` to App\Models\User
```

```php
Route::post('/sanctum/token', function (Request $request) {
    $request->validate(['email' => 'required|email', 'password' => 'required', 'device_name' => 'required']);
    $user = User::where('email', $request->email)->first();
    if (! $user || ! Hash::check($request->password, $user->password)) {
        throw ValidationException::withMessages(['email' => ['The provided credentials are incorrect.']]);
    }
    return $user->createToken($request->device_name)->plainTextToken;
});

Route::middleware('auth:sanctum')->group(function () {
    Route::delete('/sanctum/token', fn (Request $r) => $r->user()->currentAccessToken()->delete());
    Route::get('/user', fn (Request $r) => $r->user());
    Route::apiResource('customers', CustomerController::class);
});
```

Different paths? `Backend::new(url).token_route(..).revoke_route(..).user_route(..)`.
[`scripts/laravel-backend.sh`](../scripts/laravel-backend.sh) builds a complete
app like this. CI runs Elyra against it.

The Composer package [`elyracode/elyra-backend`](../laravel/README.md), in
this repository, has these routes as `Route::elyraAuth()`, the
[idempotency middleware](#idempotency-on-the-laravel-side), and the
[notifications](#laravels-notifications) controller as
`Route::elyraNotifications()`, and what `.broadcasting_from(..)` and
`UpdaterConfig::from_backend(..)` read as `Route::elyraBroadcasting()` and
`Route::elyraUpdates()`. It also gives Laravel Boost guidelines and a
skill, so agents working on the Laravel app keep what the desktop relies on
([coding agents](ai-agents.md#the-laravel-half)). It isn't on Packagist yet:
its README says how to add it from a clone of this repository.

```php
Route::elyraAuth();

Route::middleware(['auth:sanctum', Elyra\Backend\Http\Middleware\Idempotent::class])->group(function () {
    Route::elyraNotifications();
    Route::apiResource('customers', CustomerController::class);
});
```

## Calling the API

```rust
let backend = ctx.get::<Backend>();
let page: Page<Customer> = backend.get("/api/customers").query(&query).json().await?;
let customer: Customer   = backend.get(format!("/api/customers/{id}")).resource().await?;
let created: Customer    = backend.post("/api/customers").body(&input).resource().await?;
backend.delete(format!("/api/customers/{id}")).send().await?;
```

- **The token:** it's sent as `Bearer` when the user is signed in. Requests
  ask for JSON, which is what makes Laravel answer a failed validation with
  `422` JSON instead of a redirect.
- **`.json()` and `.resource()`:** `.json()` decodes the body as the type. A
  `204` decodes as `()`. `.resource()` also unwraps an API Resource's
  `{ "data": … }`, so a controller can return a model or a resource.
- **Pages:** `Page<T>` reads both of Laravel's paginators, `paginate()`'s flat
  one and an API Resource collection's `{ data, links, meta }`, and a list's
  `totals` beside `data` or in `meta` ([lists](#lists-searched-filtered-and-totalled)).
- **Nested query values** go as PHP reads them: `.query(&json!({ "filters":
  { "status": ["open"], "amount": { "min": 10000 } } }))` is
  `filters[status][]=open&filters[amount][min]=10000`; `null` and empty
  lists are left out, a `bool` is `1` or `0`.
- **The rest of the request:** `.query`, `.header`, `.timeout` and `.retry`
  work as on [`Http`](http.md), which `Backend` is built on.
- **Updates send the whole record.** An `Option` that's `None` goes as
  `null`, which is what a form means. For a partial `PATCH`, mark the
  fields `#[serde(skip_serializing_if = "Option::is_none")]`.

## Lists: searched, filtered and totalled

A `Table` over a list on the server sends its search, its filters, its sort
and its page ([RFC 0071](proposals/0071-lists-over-laravel.md)); the
package's `elyraList` answers them, on any Eloquent query:

```php
public function index(Request $request)
{
    return Invoice::query()->elyraList($request, [
        'search' => ['number', 'customer'],
        'sort' => ['number', 'due', 'amount'],
        'filters' => ['status' => 'options', 'amount' => 'range', 'due' => 'dates', 'customer' => 'text'],
        'totals' => ['amount' => 'sum'],
        'groups' => ['customer', 'status'],
    ]);
}
```

| Option | From the request | Does |
|---|---|---|
| `search` | `search` | any of the columns contains the term, ignoring case |
| `sort` | `sort`, `direction` | a listed column, else the key; then the key |
| `filters` | `filters[...]` | `text` contains, `options` one of, `range` `min`/`max`, `dates` `from`/`to` by day |
| `totals` | — | `sum`, `avg`, `min`, `max` or `count` over every matching row |
| `groups` | `group` | a listed column orders the page first, and each group on it has its count and totals ([RFC 0074](proposals/0074-grouped-rows.md)) |
| `per_page`, `max_per_page` | `per_page` | 25 by default, at most 100 |

- **Only what's listed is let through.** A filter on a column the options
  don't name, a kind not its own (a list sent for a `range`), a sort that
  isn't allowed: each is ignored. Every value is bound; `%` and `_` in a
  search or a text filter are themselves, not wildcards.
- **The totals are the list's**, over every row that matched, before the
  page: the `Table`'s foot says "Total" for them, not "This page". A sum or
  a count of nothing is 0.
- **A grouped list** (`group=customer`, a column in `groups`) is ordered by
  it first, so a group's rows are together across pages, and answers
  `groups`: each group on the page, keyed by its value as the row's JSON has
  it (`""` for none), with its `count` and the `totals` over every row of
  it that matched. A `Table`'s header says a group's whole even where the
  page cuts it.
- **The answer** is Laravel's paginator with `totals` (and `groups`)
  beside `data` (`ElyraPaginator`); under an API Resource collection
  they're in `meta`, which `Page<T>` reads too.
- **`make:resource --backend`** writes the desktop's half: a typed
  `{Model}Filters` in the list's query, and the columns' filters. The
  controller is yours; rata prints the `elyraList` call that matches.

## Many rows at once

A `Table` sets one column for many selected rows in calls of 500 keys
(RFC 0084): `PATCH /api/invoices` with `{ "ids": [...], "values": {
"status": "paid" } }`. The package answers it
([RFC 0086](proposals/0086-many-rows-in-laravel.md)):

```php
Route::patch('invoices', [InvoiceController::class, 'updateMany']); // before the resource
Route::apiResource('invoices', InvoiceController::class);

public function updateMany(Request $request)
{
    return Invoice::query()->elyraUpdateMany($request, [
        'rules' => ['status' => 'sometimes|required|in:open,paid', 'due' => 'sometimes|nullable|date'],
        'columns' => ['status', 'due'],
    ]);
}
```

- **Only what's given:** the fields in `values`, each validated with its
  `rules` (a 422 as a form's). A field not in `columns` refuses the
  request; a `unique` one for more than one id too. At most `max` ids
  (500).
- **Each row's policy:** `ability` (`update` by default) is asked of each
  model, through the query (its scopes apply); a row the policy refuses,
  or a key not found, is in `failed` with the message.
- **One transaction:** each row that passes is saved (`forceFill`, its
  events, casts and `updated_at`), or with `'quietly' => true` one
  `update()` on their keys.
- **The answer:** `{ "updated": 238, "failed": { "12": "This invoice is
  locked." } }`; the desktop marks the failed rows.
- `rata make:resource --backend` prints the method for a resource.

## Many rows deleted

The selection's *Delete* (RFC 0087) is `DELETE /api/invoices` with `{
"ids": [...] }`, answered by the package:

```php
Route::delete('invoices', [InvoiceController::class, 'destroyMany']); // before the resource

public function destroyMany(Request $request)
{
    return Invoice::query()->elyraDestroyMany($request);
}
```

Each row is found through the query and asked its policy (`ability`,
`delete` by default); the ones that pass are deleted in one transaction,
each with `delete()` (soft deletes, events and observers as usual). The
answer is `{ "deleted": 338, "failed": { "12": "This invoice is locked." } }`.

## The trash

For a model with `SoftDeletes`, `elyraList`'s `'trashed' => true` answers
the trash's `trashed=only` (and `with`), and the package restores:

```php
Route::post('invoices/restore', [InvoiceController::class, 'restoreMany']); // before the resource

public function restoreMany(Request $request)
{
    return Invoice::query()->elyraRestoreMany($request);
}
```

Each deleted row is found through the query and asked its `restore`
policy; the ones that pass are restored in one transaction. A key that
isn't deleted is in `failed` ("Not deleted."). The answer is `{
"restored": 2, "failed": {} }` ([RFC 0088](proposals/0088-the-trash.md)).

## A record's history

The package keeps who changed what, and when, for the models that say so
([RFC 0089](proposals/0089-a-records-history.md)), and the desktop's
[`<History>`](ui/history.md) shows it:

```php
use Elyra\Backend\Concerns\ElyraHistory;

class Invoice extends Model
{
    use ElyraHistory;

    /** Left out besides `$hidden` and the timestamps. */
    protected $historyHidden = ['payment_token'];
}

// app/Providers/AppServiceProvider.php
public function boot(): void
{
    \Elyra\Backend\ElyraBackend::history(); // the elyra_history table, for `php artisan migrate`
}

// routes/api.php, inside auth:sanctum
Route::elyraHistory(['invoices' => Invoice::class]);
```

- **A line** for each `created`, `updated`, `deleted` and `restored`
  event: the signed-in user, when, and each changed field `[before,
  after]`. An update that changes nothing, and a write that skips
  Eloquent's events (`quietly`, a query's `update()`), is no line.
- **A batch:** `elyraUpdateMany`, `elyraDestroyMany` and
  `elyraRestoreMany` give their rows' lines one `batch` id and its
  `batch_size`; `History::batch($size, fn () => ...)` does it for a write
  of your own.
- **`GET /invoices/{id}/history`** answers the newest 25, `?before=` a
  line's id for the next page, after the record's `view` policy (a
  deleted one's too); a record that isn't there is a 404.
- **Kept until pruned:** `php artisan elyra:history:prune --days=365`,
  scheduled, for an app that mustn't keep it forever.
- **A value put back** ([RFC 0091](proposals/0091-a-value-put-back.md)):
  `POST /invoices/{id}/history/{line}/put-back` with `{ fields }`, after
  the record's `update` policy, answers `{ put_back, skipped: { field: {
  by, at } } }`; `POST /invoices/history/batches/{batch}/put-back` puts
  each of a batch's rows back, each row's policy asked, `{ put_back,
  failed: { id: message } }`. A field changed after the line is left as
  it is. `Route::elyraHistory($models, putBack: false)` leaves them out;
  `History::putBack($model, $line)` is there for a route of your own.

`make:resource --backend --history` writes `{plural}_history` and the
detail view's card, and prints this.

### The app's activity

Every record's history in one place ([RFC 0090](proposals/0090-the-apps-activity.md)):

```php
// routes/api.php, inside auth:sanctum
Route::elyraActivity([
    'invoices' => Invoice::class,
    'customers' => Customer::class,
]);
```

| Route | Does |
|---|---|
| `GET /elyra/activity` | the lines, newest first, 25 a page, a batch as one: `models[]`, `user`, `actions[]`, `since`, `until`, `before` |
| `GET /elyra/activity/batches/{batch}` | a batch's lines, in order |
| `GET /elyra/activity/comments` | the comments on the models with `ElyraComments` ([RFC 0093](proposals/0093-comments-everywhere.md)), newest first, 25 a page, with the same filters; `actions[]` without `commented` is none |
| `GET /elyra/activity/users` | who wrote the lines, or the comments, the user may see |

Each model only for a user its policy's `viewAny` lets list them; a line's
`model` is its resource's name, as the route names it. A line's `title` is
the record's `name`, `title` or `number`, or `$historyTitle`'s attribute:

```php
protected $historyTitle = 'reference';
```

`rata make:activity --backend /api/elyra/activity` writes the commands
and the page, and prints the route.

## Comments

A record's comments ([RFC 0092](proposals/0092-comments-on-a-record.md)),
and [`<Comments>`](ui/comments.md) on the desktop:

```php
use Elyra\Backend\Concerns\ElyraComments;

class Invoice extends Model
{
    use ElyraComments;
}

// app/Providers/AppServiceProvider.php
\Elyra\Backend\ElyraBackend::comments(); // the elyra_comments table, for `php artisan migrate`

// routes/api.php, inside auth:sanctum
Route::elyraComments(['invoices' => Invoice::class]);

// routes/channels.php: the record's channel, where comments arrive live
Broadcast::channel('invoices.{id}', fn ($user, $id) => $user->can('view', Invoice::find($id)));
```

| Route | Does |
|---|---|
| `GET /invoices/{id}/comments` | newest first, 25 a page, `?before=` |
| `POST /invoices/{id}/comments` | posts `{ body }`; its mentions are notified |
| `GET /invoices/{id}/comments/people?search=` | who may be mentioned: users who may see the record |
| `PATCH /invoices/{id}/comments/{comment}` | changes `{ body }`: its author, or a user who `can('comments.moderate')` |
| `DELETE /invoices/{id}/comments/{comment}` | deletes it, the same |

- **Through the `view` policy:** a user who may see the record reads and
  comments; a record that isn't there is a 404.
- **A mention** sends `CommentMentioned` (database and broadcast) to the
  person mentioned, if they may see the record: "Ada mentioned you on
  2041", with the record's link, on the web and every desktop
  ([notifications](#laravels-notifications)). An edit tells only the
  people it newly mentions; nobody is told of their own mention.
- **Live:** each comment posted, changed or deleted is broadcast as
  `ElyraComment` on the record's private channel, `invoices.{id}`, to the
  other windows that have it open. A broadcast that fails doesn't undo
  the write.
- **Its title:** each comment keeps the record's title when it was
  posted (RFC 0093), which a mention and the activity name it by:
  `$historyTitle`'s attribute, else its `name`, `title` or `number`, or
  `commentTitle()`'s, which a model may override.
- **Offline** (RFC 0093): the generated commands mark a post, an edit
  and a delete `.queue_offline()`, so without the network they wait in
  the outbox and are sent, once, when it's back; keep the `Idempotent`
  middleware on the routes, as for the resource's own writes.

`make:resource --backend --comments` writes the commands and the card,
and prints this.

## Watching a record

A user watches a record, and is told when someone else changes it or
comments on it ([RFC 0094](proposals/0094-watching-a-record.md)):

```php
// The model, with its history and comments
class Invoice extends Model
{
    use ElyraHistory, ElyraComments, ElyraWatchers;
}

// A service provider's boot, then `php artisan migrate`
ElyraBackend::watchers();

// routes/api.php, inside auth:sanctum
Route::elyraWatchers(['invoices' => Invoice::class]);
```

| Route | Does |
|---|---|
| `GET /invoices/{id}/watchers` | `{ watching, count }` for the user |
| `PUT /invoices/{id}/watchers` | watches it; answers the same |
| `DELETE /invoices/{id}/watchers` | stops; answers the same |

- **Told:** after a history line (`ElyraHistory`) or a comment
  (`ElyraComments`), each watcher but the one who did it, who may still
  `view` the record, gets `RecordChanged` (database and broadcast, queued
  when the app has a queue): "Ada changed invoice 2041" with the fields
  changed, "Ada commented on invoice 2041" with its first line, "Ada
  deleted invoice 2041". Someone a comment mentions hears it from the
  mention, not twice.
- **A change to many** (`elyraUpdateMany`, `elyraDestroyMany`,
  `elyraRestoreMany`) is one notice per watcher: "Ada changed 12 invoices
  you watch", linked to the list.
- **Watched without asking:** whoever creates a record, comments on it,
  or is mentioned in it (and may see it) watches it from then on;
  `config('elyra.watchers.auto.created')`, `.commented` and `.mentioned`
  (`ELYRA_WATCH_CREATED`, …) turn each off.
- **The words:** a notice's title is the record's `watchedName()`
  ("invoice", from the class) and `watchedTitle()` (the comments' and
  history's title), both a model may override; the sentences go through
  `__()`, so the app's `lang/*.json` translates them.

`make:resource --backend --watch` writes the commands and the toggle in
the detail view's header, and prints this.

## Reminders

A user's reminders on a record ([RFC 0095](proposals/0095-a-reminder-on-a-record.md)),
told by the server when they're due:

```php
// The model
class Invoice extends Model
{
    use ElyraReminders;
}

// A service provider's boot, then `php artisan migrate`; it also puts
// `elyra:reminders` in the schedule, every minute.
ElyraBackend::reminders();

// routes/api.php, inside auth:sanctum
Route::elyraReminders(['invoices' => Invoice::class]);
```

| Route | Does |
|---|---|
| `GET /invoices/{id}/reminders` | the user's open ones on the record, soonest first |
| `POST /invoices/{id}/reminders` | sets one: `{ at, note }`, `at` in unix seconds |
| `GET /elyra/reminders` | the user's own, open first; `?done=1` the done ones too |
| `PATCH /elyra/reminders/{id}` | `{ at }` snoozes it (told again then), `{ done: true }` marks it done |
| `DELETE /elyra/reminders/{id}` | deletes it |

- **The user's own:** a record's through its `view` policy, and nobody
  else's reminder is found.
- **Told:** `php artisan elyra:reminders` (the schedule's, every minute;
  run the scheduler) sends each one due `ReminderDue` (database and
  broadcast, queued when the app has a queue): "Reminder: 2041", the
  note, linked to the record, or to `/reminders` when the record is
  gone. Each is told once, and again after a snooze.
- ***Done* and *Snooze* in the notice** in the OS (RFC 0104): its data's
  `action` is `reminder`, and
  `.notification_actions(NotificationActions::reminders("/api/elyra/reminders"))`
  on the `App` gives it the two buttons (an hour on), through `PATCH
  /elyra/reminders/{id}`; `.merge(...)` adds them to the app's own.
- **Its title** is the record's when it was set: `reminderTitle()`, the
  comments' or history's title, which a model may override.

`make:resource --backend --remind` writes the commands and the header's
button, `make:reminders --backend /api/elyra/reminders` the user's page,
and both print this.

## A person on a record

Who a record is assigned to ([RFC 0096](proposals/0096-assigned-to.md)):
a user's id on it, picked from the people, told when given it.

```php
// A nullable string column, `exists:users,id` in the rules
class Invoice extends Model
{
    use ElyraHistory, ElyraAssignments;

    protected $assignees = ['handler_id'];
}

// routes/api.php, inside auth:sanctum
Route::elyraPeople();
```

| Route | Does |
|---|---|
| `GET /elyra/people?search=` | the people, by name or email, 20 at most |
| `GET /elyra/people?ids[]=` | the people with these ids, by name |

- **Who's listed:** the users the `elyra.people` gate lets the user see,
  `Gate::define('elyra.people', fn ($user, $person) => …)`; any, unless
  the app defines it.
- **Told:** when a person field changes to someone other than the user
  making the change, that person gets `RecordAssigned` (database and
  broadcast, queued when the app has a queue): "Ada assigned you invoice
  2041", if they may `view` it. A change to many (RFC 0086) is one
  notice per person: "Ada assigned you 12 invoices". With
  `ElyraWatchers` (RFC 0094) they watch it from then on.
- **Named in the history:** with `ElyraHistory`, the line keeps the
  people's names beside their ids (`names`), so "Handler from Ada to
  Grace" reads after they leave.
- **The words:** `assignedName()`, `assignedNames()`, `assignedTitle()`
  and `assignedUrl()` on the model, each one it may override; the
  sentences go through `__()`.

`make:resource --backend --generate handler_id:user?` writes the
commands, the form's and the list's picker, *Assigned to me*, and prints
this.

## Approvals

A record sent to someone to approve ([RFC 0097](proposals/0097-approvals.md)):

```php
class Invoice extends Model
{
    use ElyraHistory, ElyraApprovals;

    // A change to these after approval asks again; every field by default.
    protected $approvalFields = ['total', 'customer_id'];
}

// A service provider's boot, then `php artisan migrate`
ElyraBackend::approvals();

// routes/api.php, inside auth:sanctum
Route::elyraApprovals(['invoices' => Invoice::class]);
Route::elyraPeople(); // who may be asked (RFC 0096)
```

| Route | Does |
|---|---|
| `GET /invoices/{id}/approval` | `{ approval, can: { ask, approve, decline, withdraw } }` for the user |
| `POST /invoices/{id}/approval` | asks `{ person, note }`, through the `update` policy; a waiting one is withdrawn |
| `POST /invoices/{id}/approval/approve` | by the person asked, never the one who asked |
| `POST /invoices/{id}/approval/decline` | the same, with `{ reason }` |
| `DELETE /invoices/{id}/approval` | withdrawn by the one who asked |

- **Told:** the person asked gets `ApprovalAsked` ("Ada asks you to
  approve invoice 2041"), if they may `view` it, and watches it with
  `ElyraWatchers`; the one who asked gets `ApprovalDecided`.
- **A change after approval** to one of `$approvalFields` puts it back to
  waiting, asked of the same person: "Invoice 2041 was changed after you
  approved it".
- **In the history:** with `ElyraHistory`, each step is a line (`asked`,
  `approved`, `declined`, `withdrawn`, `reopened`), the person named.
- **In the app's own rules:** `$invoice->isApproved()`, and
  `Invoice::approved()` for the approved ones,
  `Invoice::waitingFor($user)` for the ones waiting for someone, and
  `Invoice::approvalState(['declined', 'none'])` for any of the states.

### In the list

A list filters by the records' approvals
([RFC 0098](proposals/0098-waiting-for-me.md)) with a filter of kind
`approval`:

```php
return Invoice::query()->elyraList($request, [
    'filters' => ['status' => 'options', 'approval' => 'approval'],
]);
```

- **`filters[approval][]=`** any of `mine` (waiting, asked of the
  signed-in user: *Waiting for me*), `waiting`, `approved`, `declined`
  and `none` (never asked, or withdrawn); each is the record's current
  approval, and an unknown one is ignored.
- **Each row's approval beside the page,** in `approvals`, by the row's
  key: `{ state, asked_of, asked_of_name }`, in one query; a row never
  asked, or withdrawn, isn't in it. Under an API Resource collection it's
  in `meta`. `Page::approvals` reads it, and
  [`<ApprovalBadge>`](ui/approval.md#in-a-list) shows one.

### In steps

An approval can have more than one approver, one after another
([RFC 0101](proposals/0101-approval-in-steps.md)): the people the asker
picks, in order (`POST .../approval` with `{ people, note }`), then the
model's own:

```php
class Invoice extends Model
{
    use ElyraApprovals;

    // After the people asked: finance, when it's large.
    public function approvalSteps(): array
    {
        return $this->total > 10_000 ? [User::role('finance')->first()] : [];
    }
}
```

- **The next is asked when the one before approves,** told and watching
  it; the one who asked hears "Grace approved invoice 2041, now waiting
  for Linus". The record is approved when the last one approves.
- **Nobody twice, and never the one who asked;** a model's step that is
  them is left out.
- **A decline at any step ends it.** A change to `$approvalFields` after a
  yes, or part way (a step approved, a later one waiting), asks again
  from the first step, with the same people.
- **The current step is the approval:** `state`, *Waiting for me*, the
  inbox and approving many see the step that waits. The answer has
  `step`, `steps`, `people` and `done` (the steps approved before), and a
  list's `approvals` each row's `step` and `steps`.
- **Upgrading from 0.69:** `php artisan migrate` adds the columns
  (`chain`, `step`, `steps`, `people`); the rows there are requests of one
  step.

### Many at once

`Route::elyraApprovals()` also decides many records at once
([RFC 0100](proposals/0100-approve-from-where-you-are.md)):

| Route | Does |
|---|---|
| `POST /invoices/approvals/approve` | `{ ids }`: each that waits for the user approved |
| `POST /invoices/approvals/decline` | `{ ids, reason }`: the same, declined, one reason for all |

- **The same rules as one:** only the person asked, never the one who
  asked; each record in its own transaction, with its history line.
- **The rest skipped,** with why: `missing`, `hidden` (its `view`
  policy), `not-waiting`, `not-asked`. The answer is `{ decided: [ids],
  skipped: [{ id, why }] }`; at most 500 ids a call.
- **Told once for many:** the person who asked gets one `ApprovalDecided`
  per call, "Bob approved 12 invoices", linked to the list (`records`
  says which); for one, RFC 0097's notice.

`make:resource --backend --approval` writes the commands, the
*Approval* card, *Waiting for me* in the list and *Approve* for the
selected, and prints this.

## The inbox

The user's open work across the app
([RFC 0099](proposals/0099-for-me.md)): what waits for their approval,
what's assigned to them and their reminders that are due.

```php
// routes/api.php, inside auth:sanctum
Route::elyraInbox(['invoices' => Invoice::class, 'cases' => CaseFile::class]);

class CaseFile extends Model
{
    use ElyraAssignments;
    protected $assignees = ['handler_id'];

    // What's assigned counts until it's closed.
    public function scopeInbox($query)
    {
        return $query->whereNull('closed_at');
    }
}
```

| Route | Does |
|---|---|
| `GET /elyra/inbox` | `{ waiting, assigned, reminders, counts }`: each section's first 50, newest first, and how many in all |
| `GET /elyra/inbox/counts` | `{ waiting, assigned, reminders }`, for the navigation |

- **Waiting:** a model with `ElyraApprovals`, its records waiting for
  the user ([approvals](#approvals)), since they were asked.
- **Assigned:** a model with `ElyraAssignments`, its records with the
  user in one of `$assignees`, as its `scopeInbox` narrows them and not
  in a closed [stage](#stages), since they were last changed.
- **Reminders:** the user's reminders on the models named that are due
  and not done, since they were due; an item has its `reminder` (`id`,
  `at`, `note`), done and snoozed at `/elyra/reminders/{id}`.
- **An item** is `{ model, record, kind, title, url, since }`; each record
  only for a user its `view` policy lets see it, counted the same way.

`rata make:inbox --backend /api/elyra/inbox` writes the commands and the
page, and prints this.

## Teams

A record given to a team, and taken by one of it
([RFC 0102](proposals/0102-teams.md)):

```php
// A service provider's boot: the app's own teams…
ElyraBackend::teams(Team::class, of: fn (User $user) => $user->teams, members: fn (Team $team) => $team->users);
// …or, with no model, the package's `elyra_teams` (then `php artisan migrate`).
ElyraBackend::teams();

class CaseFile extends Model
{
    use ElyraAssignments;
    protected $assignees = ['handler_id'];
    protected $teamFields = ['queue_id'];
}

// routes/api.php, inside auth:sanctum
Route::elyraTeams(['cases' => CaseFile::class]);
```

| Route | Does |
|---|---|
| `GET /elyra/teams` | `?search=` (20 at most), `?ids[]=` to name them, `?mine=1` the user's own: the teams the `elyra.teams` gate lets the user see |
| `POST /cases/{id}/take` | its person field set to the user, who's in its team, when nobody has it; 409 when someone took it meanwhile |

- **Who may take it:** one of its team, through the policy's `take` when
  it has one (a queue's people often may take what they may not
  otherwise change), else its `update`.
- **Not told:** a team isn't told of each record; the inbox's *For my
  teams* (`team`, records of the user's teams that nobody has taken) and
  its count are where a team's work shows.
- **In the history** a team field's change names the team, as a person
  field's names the person.
- **A team as an approval step:** `approvalSteps()` returns a team; any
  one of it decides the step, not the one who asked; the row keeps who
  did (`decided_by`), and the inbox and *Waiting for me* show it to each
  of the team. Upgrading from 0.69: `php artisan migrate` adds the
  column.

## Away

A user away, and who decides their approvals meanwhile
([RFC 0105](proposals/0105-away.md)):

```php
// A service provider's boot: its migration, and `elyra:away` every minute.
ElyraBackend::away();

// routes/api.php, inside auth:sanctum
Route::elyraAway();
Route::elyraPeople(); // the stand-in's picker

// Someone else's period, for a lead: denied unless the app defines it.
Gate::define('elyra.away-for', fn (User $user, User $person) => $user->is_admin);
```

| Route | Does |
|---|---|
| `GET /elyra/away` | `{ away, standing_in_for }`: the user's period (now or to come) and the people they decide for now |
| `PUT /elyra/away` | `{ stand_in, starts_at, ends_at, note }`: the period, replacing the one before; without `starts_at` it starts now, without `ends_at` until they're back |
| `DELETE /elyra/away` | back |
| `PUT`, `DELETE /elyra/away/{user}` | someone else's, when the `elyra.away-for` gate allows it |

- **In their place, not instead:** an approval asked of someone away
  stays asked of them (*Waiting for Linus*, the chain's step as it
  was); their stand-in may approve or decline it by the same rules, not
  what the stand-in asked for. The row keeps who did (`decided_by`) and
  for whom (`decided_for`); the history's line has `for`; the asker is
  told *Bob (for Linus) approved invoice 2041*. The person away may still
  decide it; whoever is first decides.
- **Where it shows:** `Approvals::askedOfKeys()` holds the people the
  user stands in for now, so the inbox (each item `for`), *Waiting for
  me* and approving many follow. The approval's state answers `asked_of`'s
  `away` (`{ until, stand_in }`), and `/elyra/people` each person's.
- **Told:** the stand-in once when the period starts, with how many
  already wait (`elyra:away`, or at once when it starts now), and of each
  approval asked of the person while away. Nothing when it ends: what's
  left is theirs again.
- **Approvals only:** assigned work isn't handed on; one stand-in a
  period; a stand-in's own stand-in isn't followed, and two people can't
  stand in for each other at the same time.
- **Upgrading from 0.70:** `php artisan migrate` adds `decided_for` to
  the approvals table.

`rata make:away --backend /api/elyra/away` writes the commands, the page
and the banner, and prints this ([Resources](resources.md#away)).

## Due by

A date a record's work is due by, and the person assigned told before
it's late ([RFC 0106](proposals/0106-due-by.md)):

```php
class CaseFile extends Model
{
    use ElyraAssignments;
    protected $assignees = ['handler_id'];
    protected $dueField = 'due_on';            // a day, due by its end
    // protected $casts = ['due_at' => 'datetime']; with `$dueField = 'due_at'`: a moment
}

// A service provider's boot: its table, and `elyra:due` every minute.
ElyraBackend::due(['cases' => CaseFile::class]);

// The controller's list: the `due` filter.
CaseFile::query()->elyraList($request, ['filters' => ['due_on' => 'due', /* ... */]]);
```

- **A day or a moment:** a date column is due by the end of that day in
  the app's timezone (`config('app.timezone')`); a column the model casts
  to `datetime` at that moment. No working days: the date is read as
  given.
- **The list's `due` filter:** `overdue`, `today`, `week` (within seven
  days) and `none`, any of them, by the server's clock. `overdue()` and
  `dueBefore($at)` are scopes for the app's own queries.
- **The inbox:** an assigned or team item has `due` (Unix seconds) and
  `overdue`; *Assigned to me* and *For my teams* put what's due first,
  soonest first, then the rest newest first. The answer has `overdue`
  (how many of the user's own) and `now`; not in `counts`, which the
  navigation adds up.
- **Told:** `elyra:due` tells the person assigned *Case 2041 is due
  tomorrow* (or *today*) on the morning before (`elyra.due.morning`,
  08:00 by default) and *Case 2041 is overdue* once when it passes; a
  moved date or another person is told again. Not the team, not a record
  the model's `scopeInbox` leaves out, not a record nobody has. The
  notice's `action` is `due`.

## Escalation

Someone else told when work waits too long: an overdue record, or an
approval still waiting ([RFC 0109](proposals/0109-escalation.md)).

```php
class CaseFile extends Model
{
    use ElyraAssignments;
    protected $dueField = 'due_on';
    protected $escalateAfter = '1 day';   // past due: '4 hours', '2 days', or seconds

    /** Who is told: a user, users, a team (its people), or null for nobody. */
    public function escalateTo(string $why): mixed   // `due` or `approval`
    {
        return $this->team?->lead;
    }
}

// The same `ElyraBackend::due([...])`: `elyra:due` escalates too.
ElyraBackend::due(['cases' => CaseFile::class]);
```

```dotenv
# An approval waiting this long is escalated; unset, never.
ELYRA_APPROVALS_ESCALATE_AFTER="3 days"
```

- **When:** a record of `due()`'s models, past its due moment by
  `$escalateAfter` (a day unless it says; `escalateAfter(int $due): int`,
  a method returning the moment, for working days), still open (the
  model's `scopeInbox`, not a closed stage), assigned or not. An approval
  that has waited `elyra.approvals.escalate_after`, for a model with
  `escalateTo()`.
- **Told once** per due date or approval request, kept in
  `elyra_escalations`: *Case 2041 is 2 days overdue: Grace has it*
  (*nobody has it*, *team Support has it*), *Invoice 88 has waited 6 days
  for Omar's approval*. A moved date or a new request is told again.
  Someone away is told through their stand-in (RFC 0105); not the person
  who has it, nor who decides the approval, nor anyone who can't `view`
  it. The notice's `action` is `escalated`, the kind an app's notice
  buttons ([RFC 0103](proposals/0103-act-from-the-notification.md)) name
  (*Assign to me* is the app's), with `why`.
- **Nothing moves:** the work stays where it is.
- **The history:** a line by the app, *Escalated to Lena: overdue*.
- **The inbox:** *Escalated to me* (`escalated`), while it's still late
  by the same date or the same request waits, each item with `why`,
  `late` (when it was due or asked) and `holder` (`{ id, name, team }`,
  or null), the longest late first; in `counts`.
- **Stuck in a stage** ([RFC 0111](proposals/0111-stuck.md)): a stage's
  `'escalate' => '5 days'` (or `true`, as soon as it's `stale`) tells
  `escalateTo('stale')` of a record that's been in it that long, once per
  stay (keyed by when it entered the stage; moved out and back, it's a
  new one), over the models `Route::elyraStages()` names, with
  `ElyraBackend::stages()` keeping the moves (it schedules `elyra:due`
  too). *Case 2041 has been in Waiting for 9 days: Grace has it*; the
  history's line names the stage; the inbox's item has `stage` while
  it's still there. A closed stage never escalates, nor a record whose
  since isn't known.
- **For the app:** the event `RecordEscalated` (`$record, $why, $to`)
  after the people are told, for a webhook or a chat message.
  `elyra:due --now=<unix>` runs it as at that moment.

## Stages

Where a record's work is, and the ways it moves on
([RFC 0107](proposals/0107-stages.md)): declared by the model, kept by
the server on every write.

```php
class CaseFile extends Model
{
    use ElyraStages;
    protected $stageField = 'stage';   // `stage` unless it says

    protected function stages(): array
    {
        return [
            'new'     => ['next' => ['open']],
            'open'    => ['label' => 'In progress', 'next' => ['waiting', 'sent', 'solved']],
            'waiting' => ['next' => ['open', 'solved']],
            'sent'    => ['next' => ['solved'], 'approved' => true],
            'solved'  => ['next' => ['open'], 'closed' => true, 'ability' => 'close'],
        ];
    }
}

// routes/api.php, inside `auth:sanctum`:
Route::elyraStages(['cases' => CaseFile::class]);

// The controller's list: the `stage` filter.
CaseFile::query()->elyraList($request, ['filters' => ['stage' => 'stage', /* ... */]]);
```

- **The stages, in order:** the first is a new record's (an empty stage
  is set to it; another is refused). `label` is the stage's name, through
  `__()`, else the key humanized.
- **The rules:** `next`, the stages it may go to (without, any other);
  `ability`, the policy ability the user needs to move it there (`update`
  without); `approved`, only an approved record
  ([approvals](#approvals)); `closed`, done: out of the inbox, the team's
  queue and the due notices, without a `scopeInbox`.
- **On every write:** the move route and the resource's own update alike
  (the model's `updating` event): a way that isn't there, or an approval
  that's missing, is a 422 with why (*New can't go to Solved*, *Not
  approved yet: Sent needs an approval*), an ability the user hasn't a
  403. `Stages::force(fn () => ...)` writes without the rules: a seeder,
  an import, a migration.
- **A move is a change like any other:** a history line, and the
  watchers told *Ada moved case 2041 to Solved* (*In progress → Solved*);
  the person assigned too, when someone else moved it and they don't
  watch it. It doesn't undo an approval: the stage field is bookkeeping.
  `StageMoved($record, $from, $to, $by)` after each, for what the app
  does on entering a stage.
- **Scopes:** `open()` (not closed), `inStage('waiting')`, and
  `isClosed()`.

| Route | Does |
|---|---|
| `GET /elyra/stages/{resource}` | `{ stages: [{ key, label, closed }], counts }`: the model's stages, and how many records are in each (`viewAny`) |
| `GET /{resource}/{id}/stage` | `{ stage, label, closed, next }`: `next` the stages this user may move it to now (`view`) |
| `POST /{resource}/{id}/stage` | `{ to }`: moved, by the rules; its stage after |

The list's `stage` filter takes the keys, `_open` (not closed) and
`_closed`, any of them; a key can't start with `_`, so a stage named
`open` is its own. `<Stage>` and `<StageBadge>` are the desktop's
([ui/stage.md](ui/stage.md)); `rata make:resource --backend --generate
... stage:stage(new,open,solved)` writes them, the commands and the filter,
and prints the model's `stages()` to edit.

## The board

A list with stages as a board ([RFC 0108](proposals/0108-the-board.md)):
a column per stage, its count and its first page, by the list's search
and filters, in one answer.

```php
// The controller's list: `board=1` answers the board.
return CaseFile::query()->elyraList($request, [
    'filters' => ['stage' => 'stage', 'handler_id' => 'options', /* ... */],
    'board' => 'stage',
]);
```

`GET /api/cases?board=1&search=acme` answers:

```json
{ "stages": [
  { "key": "new", "label": "New", "closed": false, "count": 8, "page": 1,
    "data": [{ "id": 2041, "title": "…", "stage_next": ["open"] }] }
] }
```

- **Each stage** in the model's order, with its `count` over every
  record that matched, and its first `per_stage` (25): in the list's sort
  when it asks for an allowed one other than the key, else due first (soonest, the undated
  after) and then newest.
- **A closed stage** answers its count and its latest five
  (`closed_per_stage`), by when they changed.
- **Each card** has `stage_next`: the stages this user may move it to
  now ([stages](#stages)), so a drag knows without asking.
- **One column's next page:** `stage=open&page=2` (and `per_stage`).
- The move is the stage's `POST /{resource}/{id}/stage`.

`<Board>` is the desktop's ([ui/board.md](ui/board.md)); `rata
make:resource --backend --board --generate ... status:stage(...)` writes
the command, the route and the toggle.

## Time in stage

How long work sits in each stage, and how long it takes from start to
done ([RFC 0110](proposals/0110-time-in-stage.md)):

```php
// A service provider's boot: the moves' table (then `php artisan migrate`).
ElyraBackend::stages();

protected function stages(): array
{
    return [
        'new' => ['next' => ['open']],
        'waiting' => ['next' => ['open', 'solved'], 'stale' => '3 days'],   // or seconds
        // ...
    ];
}
```

- **Each move is kept** in `elyra_stage_moves` (`from`, `to`, `at`, who),
  a new record's first stage included, on the same write. Without the
  table nothing is kept, and nothing below is answered.
  `Stages::moves($record)` reads a record's.
- **Since when:** `GET /{resource}/{id}/stage` gains `since` (Unix
  seconds, null when it isn't known) and `stale`; so does each board card
  (`stage_since`, `stale`). A stage's `stale` only marks; its
  `'escalate'` tells someone ([escalation](#escalation), RFC 0111).
- **The times:** `elyraList` with `'board' => 'stage'` answers `times=1`
  (`from`, `to`, Unix seconds; the last 30 days unless they say), by the
  list's search and filters:

  ```json
  { "stages": [{ "key": "waiting", "label": "Waiting", "closed": false,
      "entered": 12, "left": 9, "median": 172800, "p90": 950400,
      "now": 9, "oldest": 1759276800 }],
    "cycle": { "count": 30, "median": 345600, "p90": 1209600 },
    "from": 1762041600, "to": 1764633600 }
  ```

  A stay counts in the period it ends (`left`, `median`, `p90`, seconds);
  `entered` began in it; `now` and `oldest` are the stage as it is. A
  record that went back has a stay each time. The cycle is from a
  record's first stage to the last time it entered a closed one, for the
  ones closed in the period. Calendar time; computed when asked.
- **The records from before:** `php artisan elyra:stage-moves
  --from-history` writes their moves once from the history (RFC 0089)
  where the model keeps one; else only the first stage at `created_at`,
  and its time in a later stage stays unknown until it next moves.

`<StageTimes>` shows them ([ui/stage-times.md](ui/stage-times.md));
`--board` writes `/{plural}/board/times` and `{plural}_stage_times`.

## Saved views on the server

A list's saved views ([RFC 0070](proposals/0070-saved-views.md)) are kept
on the server when the app asks for them there
([RFC 0076](proposals/0076-views-on-the-server.md)): the user's own on
every machine they sign in on, and the ones shared with the team.

```rust
Backend::new("https://crm.example.com").views()
```

```php
// routes/api.php
Route::middleware('auth:sanctum')->group(function () {
    Route::elyraViews();
});

// app/Providers/AppServiceProvider.php
public function boot(): void
{
    \Elyra\Backend\ElyraBackend::views(); // the elyra_views table, for `php artisan migrate`
}
```

| Route | Does |
|---|---|
| `GET /elyra/views?list=customers` | the user's views of the list, and the shared ones; `can_share` |
| `POST /elyra/views` | saves one: `list`, `name`, `definition`, `shared` |
| `PUT /elyra/views/{id}` | renames it, saves its definition again, or shares it |
| `DELETE /elyra/views/{id}` | deletes it |

- **The list** is the `Table`'s `persist`; **the definition** is RFC
  0070's view (`filters`, `search`, `sort`, `direction`, `group`,
  `columns`), kept as the desktop sent it, at most 16 KB, never read by the
  server.
- **Sharing** needs the ability `elyra.views.share`: a Gate, or a
  permission (spatie's), the app grants. Without it, no one shares. A
  shared view is changed or deleted by its owner, or by a user who may
  share; a name is the user's once per list, and a shared one the team's
  once per list (a `422` on `name` otherwise).
- **Offline**, a list's last answer (kept in the settings store) is read,
  and a write waits in the outbox ([working offline](#working-offline)).
  Signing out forgets the copies.
- **Each write** broadcasts `ElyraViewsChanged` on the user's channel, so
  their other machines read the list again; a teammate's shared view is
  seen the next time the menu opens.
- **The first time** a machine reads a list's views from the server, its
  own (kept by 0.63–0.65 in the settings store) are saved there, unshared,
  and the machine's copy deleted.
- **A server without the routes** (`404`) keeps the views on the machine,
  as an app without `.views()` does. `php artisan vendor:publish
  --tag=elyra-views` copies the migration, for an app that edits it.

## Laravel's answers

| Laravel | `BackendError` | The frontend sees |
| --- | --- | --- |
| `422 { errors }` | `Validation` | a `ValidationError`, per field, as from a local command |
| `401`, `419` | `Unauthenticated` | kind `unauthenticated`; the token is forgotten and `elyra:auth` says `expired` |
| `403 { message }` | `Forbidden` | kind `denied`, with Laravel's message |
| `404` | `NotFound` | kind `not-found` |
| `409`, `412` | `Conflict` | kind `conflict`, with Laravel's message (see [Conflicts](#conflicts)) |
| `429` + `Retry-After` | `TooManyRequests` | kind `too-many-requests`, saying when |
| `5xx` | `Server` | kind `server`, without the error page |
| no answer | `Unreachable` | kind `offline` |

`?` in a command turns each into the right error. The kind reaches the
frontend as `CommandError.kind`, from a command and from a live query's
re-run, so the UI can say "you're offline" rather than show an error.

[Working offline](#working-offline) adds two that Laravel never sends. A
write that waits in the outbox is `Queued`, kind `queued`, and signing out
with writes waiting is `PendingChanges`, kind `pending_changes`.

## Signing in

```rust
let auth = ctx.get::<Auth>();
auth.sign_in("ada@example.com", "secret").await?;   // a 422 for bad credentials
let user: User = auth.user().await?;                // GET /api/user, cached
auth.sign_out().await?;                             // revoke, forget
```

- **The token lives in the OS keychain only**, never in the webview or a
  file. It's restored when the app starts, so a signed-in user stays signed
  in. With no keychain (Linux without Secret Service), sign-in fails, and
  the token the server just issued is revoked.
- **The device is named `<host> · <app>`**, so the user recognizes it among
  their tokens on the web.
- **A `401` from any request signs the user out**, and `elyra:auth` carries
  `{ signedIn: false, reason: "expired" }`.

From the frontend, through `/__auth/*` (`Capability::Auth`, granted by
default):

```ts
import { auth, onSignedOut, ValidationError } from "@elyra/runtime";

try {
  await auth.signIn(email, password);
} catch (e) {
  if (e instanceof ValidationError) errors = e.errors;   // { email: ["…"] }
}
$auth;                                                    // { signedIn, user, reason }
onSignedOut((reason) => reason === "expired" && toast("Please sign in again"));
```

## A server chosen at sign-in

Some products aren't one server. Each company runs its own, and the user
types its address on the sign-in screen. `Backend::chosen_at_sign_in()`
is a backend with no server until then
([RFC 0021](proposals/0021-backend-chosen-at-sign-in.md)):

```rust
App::new().backend(
    Backend::chosen_at_sign_in()
        .user_route("/api/v1/me")
        .broadcasting_from("/api/desktop/broadcasting"),
)
```

- **Every builder method works** as for `Backend::new(url)`. The routes are
  paths, and the broadcaster's socket goes to the chosen server's host
  unless the settings say otherwise.
- **Before a server is chosen, a request fails** with
  `BackendError::NoServer`, kind `unauthenticated`, as for a user who isn't
  signed in. Nothing is sent anywhere. The UI shows its sign-in screen, as
  it would anyway.
- **`Auth::sign_in_with_token` chooses it** (below). The address is
  normalised (`https://acme.example.com/` is `https://acme.example.com`)
  and must be an `http` or `https` URL.
- **It's remembered while the user is signed in.** It's in the keychain
  under `backend-server`, beside the token, which is under
  `backend-token:<server>` as for any backend. At the next start the app is
  signed in to the same server.
- **Signing out forgets it**, and so does a `401`. The next start shows the
  sign-in screen. If the app wants to fill the address in for the user, it
  keeps it itself (it isn't a secret: the [store](store.md) will do).
- **The broadcasting settings come from the server** with
  `.broadcasting_from(path)`, since each server has its own Reverb or
  Pusher and the app can't know its key when it's built. After each
  sign-in or switch, and at a start that restores one, the app sends a
  `GET` to the path as the user, before it connects. The answer looks like
  this:

  ```json
  { "key": "…", "host": "ws.acme.example.com", "port": 443, "scheme": "wss" }
  ```

  `host`, `port` and `scheme` may be left out. They default as for
  `Broadcasting::pusher(key)`, to the server's own host. A `{ "data": … }`
  wrapper is fine. Nothing of it is kept: the key is public, and it's read
  again each time. No answer (or a `5xx`, a `429`) is tried again with the
  connection's backoff. A `404`, a `403`, or settings without a key leave
  broadcasting off for this sign-in, with a warning in the log. Everything
  else works. The follows and the auth route are still the app's. For an
  auth route other than `/api/broadcasting/auth`, add
  `.broadcasting(Broadcasting::pusher("").auth_route(..))`; its key is
  replaced by the server's.

  `Route::elyraBroadcasting()` from
  [`elyracode/elyra-backend`](../laravel/README.md) serves it, inside the
  `auth:sanctum` group: the default broadcast connection's key, host, port
  and scheme (Reverb's `REVERB_*`, or Pusher's, its socket host from the
  cluster). When the desktop reaches Reverb at another address than Laravel
  publishes to, as behind a proxy, `ELYRA_BROADCASTING_HOST`, `_PORT` and
  `_SCHEME` say which. Without a Reverb or Pusher connection it's a `404`,
  and the desktop runs without broadcasting.
- `backend.base_url()` is the server, `None` until it's chosen.
  `Auth::sign_in(email, password)` needs one too: with none, it fails with
  `NoServer` as any request does.

## A token from elsewhere

`Auth::sign_in` posts an email and password to Sanctum's token route. An app
that signs in another way, such as OAuth's device authorization grant
through the browser (SSO, 2FA), ends up holding a token and the user's
profile. `sign_in_with_token` adopts them:

```rust
let me: Value = /* the profile the device grant's last step answered */;
ctx.get::<Auth>()
    .sign_in_with_token("https://acme.example.com", &access_token, me)
    .await?;
```

From then on it's as after `sign_in`. Requests carry the token, the
broadcaster connects, the abilities are read, notifications arrive, and
`elyra:auth` says `{ signedIn: true, user }`.

- **The server:** for `Backend::chosen_at_sign_in()`, the first argument
  chooses it. For `Backend::new(url)`, it must be that server, written any
  way that normalises to it. Another one is an error: an app with a fixed
  server can't be pointed elsewhere.
- **The token is kept in the keychain** as `sign_in` keeps one. With no
  keychain, it fails with `BackendError::Keychain` and nothing changes. It
  isn't revoked: the app got it, and the app decides.
- **The user value is what `auth.user()` returns** and what `elyra:auth`
  carries, without asking the server. It isn't kept across restarts: at
  the next start it's read from `user_route` the first time it's needed. A
  keychain entry is the wrong place for a profile, which can be larger
  than Windows allows (2.5 KB) and goes stale. So point `user_route` at a
  route that answers the same shape.
- **The user's id** names the user's channel, the user among presence
  members, and whose offline copy it is. It's at `id` unless
  `.user_id_path("user.id")` says otherwise, for a route that answers
  `{ "user": { "id": 7 }, "workspace": { … } }`.
- **Signing out** works as before. `sign_out()` revokes the token at
  `revoke_route` (a `DELETE`, as the user) and forgets it, so point that
  route at whatever revokes this kind of token.

## Switching

A user in several workspaces of the same product may hold one token per
workspace, each scoped to its workspace. The app keeps those in its own
keychain entries, and lets the user switch between them as Slack does.
Switching means calling `sign_in_with_token` again while signed in, with the
other token and its profile:

```rust
auth.sign_in_with_token(&server, &tokens.get(workspace)?, me).await?;
```

- **No sign-out between.** `elyra:auth` is sent once, `{ signedIn: true }`
  with the new user, so the `$auth` store goes from one user to the other.
  `onSignedOut` isn't called.
- **The broadcaster reconnects** with the new token. It subscribes to the
  app's channels again, and to [the channels named from the
  user](#channels-from-the-user) as the new user names them.
- **The abilities are read again.** They're forgotten first, so there's no
  moment with the last workspace's.
- **Everything live that read the backend re-runs.** Every backend read
  depends on `backend::ALL_KEY` as well as its resource.
- **Notifications** are counted again from the new user's list, once the
  broadcaster has reconnected.
- **The server's offline copy of reads is dropped.** Another token's
  answers to the same URL can differ (another workspace), so none is ever
  answered from the last one's. With
  [a copy per workspace](#a-copy-per-workspace), each keeps its own
  instead. Other servers' copies stay. The outbox
  stays: each write waits for its own user's turn. A switch that keeps the
  user's id but changes the token would send the waiting writes with the
  new token, so it's refused with `PendingChanges` (kind `pending_changes`)
  until they're sent or discarded.
- **Another server** needs a sign-out first, unless the backend is signed in
  to [several at once](#signed-in-to-more-than-one-server).

### A copy per workspace

Dropping the copy at each switch is safe, but a user who moves between
workspaces all day loses it each time, and can't switch while a write
waits. `.offline_scope_path(..)` says where the workspace is in the user
value. The copy and the outbox are then kept per workspace as well as per
user:

```rust
Backend::chosen_at_sign_in()
    .user_route("/api/v1/me")        // { "user": { "id": 7 }, "workspace": { "id": 3 } }
    .user_id_path("user.id")
    .offline_scope_path("workspace.id")
```

- **A switch keeps the last workspace's copy.** Each workspace answers only
  from its own, so switching back while offline still shows what it last
  read.
- **A write waits for its own workspace.** It's sent only while that
  workspace is the one signed in to, with its token, so a switch to another
  workspace isn't refused. The same workspace with another token still is,
  as above.
- **At a start offline,** the workspace the user was in answers from its
  copy: which one it was is kept beside the user's id
  (`backend-scope:<server>`, and the ones visited under
  `backend-scopes:<server>`).
- **Signing out** counts and drops every workspace's writes on that server,
  and forgets every workspace's copy, not only the one it's in.
  `Account.pending` ([several servers](#signed-in-to-more-than-one-server))
  counts them all too.
- **No workspace in the user value** (the path doesn't lead anywhere): it
  behaves as without `offline_scope_path`, copy dropped at a switch.

## Signed in to more than one server

Some people work in more than one company's server: their employer's, and a
customer's. `.multiple_servers()` keeps them signed in to each, one of them
active, and moves between them without signing out
([RFC 0022](proposals/0022-multiple-servers.md)):

```rust
App::new().backend(
    Backend::chosen_at_sign_in()
        .multiple_servers()
        .user_route("/api/v1/me")
        .broadcasting_from("/api/desktop/broadcasting")
        .offline(),
)
```

```rust
let auth = ctx.get::<Auth>();
auth.sign_in_with_token("https://acme.example.com", &acme, acme_me).await?;   // Acme active
auth.sign_in_with_token("https://kunde.example.com", &kunde, kunde_me).await?; // added, Kunde active
for account in auth.accounts() {             // Account { server, user_id, user, active, pending, failed }
    println!("{} {}", account.server, account.active);
}
auth.switch_to("https://acme.example.com").await?;     // nothing revoked
auth.sign_out_of("https://kunde.example.com").await?;  // Kunde's token revoked, Acme goes on
auth.sign_out_all().await?;                            // each revoked on its own server
```

- **One account per server.** Each has its own token
  (`backend-token:<server>` in the keychain), the user's id beside it
  (`backend-user:<server>`), its own offline copy and its own outbox. The
  list is under `backend-servers`, the active one under `backend-server`,
  and both outlive a restart. The user value is known per server for the
  run (`Account.user`), as given to `sign_in_with_token` or read while that
  server was active; at a start it's `None` until the server is active and
  `auth.user()` reads it.
- **Signing in to another server adds it** and makes it active. The others
  stay signed in, untouched. Signing in again to one already in the list
  replaces its token (another workspace there: the same rules as a
  [switch](#switching)).
- **`switch_to(server)`** makes another one active. Requests go there with
  its token; the broadcaster reconnects there (its settings, its key, the
  channels named from its user, and the presence channels windows want);
  abilities are read again; everything live that read the backend re-runs;
  its outbox carries on. `elyra:auth` is sent once, `{ signedIn: true,
  user, server }`. Nothing is revoked, and no copy is dropped.
- **`sign_out_of(server)`** revokes that server's token, there, and forgets
  it and its copy. The active one: the next in the list becomes active
  first, so the UI never shows "signed out". The last one is a sign-out as
  always. `sign_out()` is `sign_out_of` the active server;
  `sign_out_all()` leaves every one, the active one last.
- **A `401`** signs out of that server alone, and the next one becomes
  active.
- **`elyra:accounts`** carries `{ accounts, active, signedOutOf, reason }`
  after each change: `signedOutOf` and `reason` (`"signed-out"`,
  `"expired"`) name a server just left.
- **Without `.multiple_servers()`** nothing changes: another server needs a
  sign-out first, and `accounts()` lists the one signed in to, if any.

From the frontend:

```ts
import { accounts, auth, onSignedOutOf } from "@elyra/runtime";

$accounts.accounts;                      // [{ server, userId, user, active, pending, failed }]
await auth.switchTo("https://acme.example.com");
await auth.signOutOf("https://kunde.example.com");   // kind pending_changes while its writes wait
onSignedOutOf((server, reason) => toast(`Signed out of ${server}`));
```

The [`<AccountSwitcher>`](ui/account-switcher.md) from `@elyra/ui` is all
of it in a menu: the servers, switching, and signing out, asking before it
drops changes that haven't been sent.

Signing *in* to a server stays the app's Rust code: a page can move between
the servers the user signed in to, and leave them, never point a token at a
new host.

**Each account's outbox, counted.** `Account.pending` and `Account.failed`
are that server's writes waiting and refused, whether it's active or not,
and `elyra:accounts` is sent again whenever they change. The
[`<AccountSwitcher>`](ui/account-switcher.md) shows them under each server.

**Offline, per server.** Each server's reads are answered only from its own
copy, kept across switches. A write queued on one server is tagged with that
server and its user, and is sent only there, with that server's token: it
waits, untried, while another server is active, and goes when its own is
active again. The outbox, `$outbox` and `$connection.pending` are the active
server's. Signing out of a server with writes waiting is refused with
`PendingChanges`; `sign_out_of_discarding(server)` drops them, returns how
many, and dispatches `OutboxDropped { server, count }`.

### A token per workspace

On some servers a token names one workspace: a user in three workspaces
holds three tokens. `.token_per_workspace(..)` says where the workspace is
in the user value, and `Auth` keeps every workspace's token and user beside
the others' on that server
([RFC 0031](proposals/0031-a-token-per-workspace.md)):

```rust
Backend::chosen_at_sign_in()
    .multiple_servers()
    .user_route("/api/v1/me")             // { "user": { "id": 7 }, "workspace": { "id": 3, "name": "Support" } }
    .user_id_path("user.id")
    .token_per_workspace("workspace.id")
```

```rust
let auth = ctx.get::<Auth>();
for w in &approved.workspaces {                        // one sign-in per workspace,
    auth.sign_in_with_token(&server, &w.token, me(&user, w)).await?; // the last one in use
}
auth.accounts()[0].workspaces;                         // [Workspace { id, user, active, pending, failed }]
auth.switch_workspace(&server, "12").await?;           // nothing revoked
auth.sign_out_of_workspace(&server, "7").await?;       // its token revoked, the rest go on
let unread: Inbox = auth.request_in(&server, "7", Method::Get, "/api/v1/inbox")?.json().await?;
```

- **Kept per workspace:** its token (`backend-token:<server>#<workspace>`)
  and who the user is there (`backend-workspace:<server>#<workspace>`, the
  user value as given to `sign_in_with_token`), listed under
  `backend-workspaces:<server>`. Unlike the server's user, they outlive a
  restart: at a start the user of the workspace in use is known before the
  server is asked, and `Account.workspaces` lists every workspace with its
  user, for a switcher. `backend-token:<server>` stays the token in use.
- **The offline copy and the outbox** are kept per workspace, as
  [`offline_scope_path`](#a-copy-per-workspace) keeps them.
- **`switch_workspace(server, workspace)`** puts its token in use: a
  [switch](#switching) on the active server, nothing revoked; on another
  server, that server becomes active in that workspace.
- **`sign_out_of_workspace(server, workspace)`** revokes that token, with
  itself, and forgets it. The one in use: the server's next workspace takes
  its place. The server's last: `sign_out_of(server)`. Refused with
  `PendingChanges` while its writes wait.
- **`sign_out_of(server)`** revokes every workspace's token there.
- **A `401`** ends the workspace whose token was refused: the server's next
  is in use, `elyra:auth` says `signedIn: true` once, with its user, and
  `elyra:accounts` names it in `signedOutOfWorkspace` with `reason:
  "expired"`. The server's last workspace: the server is signed out of, as
  without workspaces.
- **`request_in(server, workspace, method, path)`** asks a workspace that
  isn't in use, with its token. A `401` there signs nothing out: the app
  decides.
- **Another user signing in on the server** forgets the workspaces of the
  one before.
- **`update_user(user)`** keeps the user as the server describes them now
  (a profile changed) as the workspace's; reading `user_route` again does
  too.

From the frontend, `auth.switchWorkspace(server, workspace)`,
`auth.signOutOfWorkspace(server, workspace)`, `$accounts.accounts[i].workspaces`
and `onSignedOutOfWorkspace((server, workspace, reason) => …)`; signing in
to a workspace stays the app's Rust code.

**Updates from the server.** An app distributed from each customer's own
server, behind sign-in, asks that server for its updates:
`UpdaterConfig::from_backend("/api/desktop/update", version)` sends
`GET /api/desktop/update?platform=…&version=…` to the active server as the
signed-in user, and downloads the release only from that server's origin,
with the same token. Signed out, nothing is asked; after a switch, the new
active server is. `Route::elyraUpdates()` from `elyracode/elyra-backend`
serves it, from the releases `php artisan elyra:release` puts on a disk.
See [the updater](updater.md#on-the-laravel-side)
([RFC 0024](proposals/0024-backend-updates.md)).

## Live queries

A live command that reads from the backend updates itself when this app
writes, and re-runs only what the write could have changed
([RFC 0017](proposals/0017-record-invalidation.md)):

| a `GET` of | depends on |
|---|---|
| `/api/customers?page=2` (a list) | the resource's **lists**, `backend:list:/api/customers` |
| `/api/customers/count` (a part of the list) | the same lists |
| `/api/customers/42` (a record) | **that record**, `backend:/api/customers/42` |
| `/api/customers/12/notes` (under a record) | its own lists, and record 12 |

Every read also depends on its **resource**, `backend:/api/customers`, and
each path it's under. The resource is the path without its query and
trailing ids (a number, UUID or ULID).

- **A write** (`POST`, `PUT`, `PATCH`, `DELETE`) re-runs the lists, and the
  record its path names. `PUT /api/customers/40` re-runs the lists and the
  view of customer 40, not customer 42's. `POST /api/customers` re-runs the
  lists. `POST /api/customers/40/archive` is a change to customer 40.
- **`.with_lists()`** on a record's `GET` makes it re-run on every change
  to the resource. Use it for an endpoint that shows other records too.
- **`ctx.invalidate(&backend::resource_key("/api/customers"))`** re-runs
  every view of the resource. `ctx.depends_on(&backend::list_key(..))`
  re-runs on every change to it. `ctx.depends_on` and `ctx.invalidate`
  cover paths that aren't shaped like an `apiResource`.
- `LiveRegistry::stats()` and the inspector say how often each query
  re-ran and how often its result changed.

As with the database, a live command's re-run may not write.

Changes made elsewhere, on the web or in a colleague's app, come in through
broadcasting.

## Broadcasting: changes made on the web

Laravel announces its changes with
[broadcasting](https://laravel.com/docs/broadcasting), and the app listens
the way Laravel Echo does in a browser ([RFC 0006](proposals/0006-laravel-broadcasting.md)):

```rust
App::new().backend(
    Backend::new("https://crm.example.com")
        .broadcasting(Broadcasting::pusher("app-key"))   // REVERB_APP_KEY
        .follow("customers", "/api/customers"),          // private-customers → re-run what read /api/customers
)
```

- **The connection:** the Pusher protocol, which [Askr](https://github.com/kwhorne/askr)
  (`--pusher`), Reverb and Pusher speak. It goes to the backend's own host,
  as Askr serves it; `.host()`, `.port()` and `.scheme("ws")` point it at a
  Reverb on its own port. It's `wss` only, except to loopback.
- **When:** once the user is signed in, and it closes on sign-out. A dropped
  connection reconnects, backing off from 1 s up to 30 s, and then re-runs
  everything followed, since events sent meanwhile are lost.
- **Private channels** are authorized by the backend, as the signed-in user,
  at `/api/broadcasting/auth`. The app secret stays on the server.
- **`->toOthers()`:** while connected, `Backend` sends `X-Socket-ID`, so
  Laravel can skip the app whose own write already re-ran its queries.

Each event on a followed channel does three things:

1. It **re-runs the live queries** it could have changed, coalesced, and
   pushed only if the result changed. An event whose `model` names its
   record (Laravel's model broadcasting: `CustomerUpdated { model: { id: 40,
   … } }`) re-runs the lists and the views of customer 40. Any other event
   re-runs everything that read the resource. A model whose route key isn't
   `id` says so: `.record_key("/api/invoices", "uuid")`.
2. It's a **domain event**, `BackendEvent { channel, event, data }`:
   `App::listen(|e: BackendEvent, ctx| …)` for a notification or a log.
3. It **reaches the windows** on `elyra:backend`:

```js
import { onBackendEvent, broadcasting } from "@elyra/runtime";

onBackendEvent("customers", "CustomerUpdated", (data) => toast(`${data.model.name} was updated`));
// $broadcasting.state: "connecting" | "connected" | "offline"
```

The data is the server's, untrusted like any input. Re-running a query
doesn't read it, only the fact that something changed. `.follow_public(..)`
follows a public `Channel`; presence channels have [their own section](#who-else-is-here-presence),
and so do [private channels a window listens to](#a-window-listens-private-channels-per-record).

On the Laravel side, the model announces itself and a channel rule says who
may listen:

```bash
php artisan install:broadcasting --reverb   # or Askr: `askr serve --pusher`
```

```php
// app/Models/Customer.php
class Customer extends Model
{
    use BroadcastsEvents;

    public function broadcastOn(string $event): array
    {
        return [new PrivateChannel('customers')];
    }
}

// routes/channels.php
Broadcast::channel('customers', fn ($user) => true);
```

```php
// bootstrap/app.php — channel auth under /api, with the Sanctum token
->withBroadcasting(__DIR__.'/../routes/channels.php', [
    'prefix' => 'api', 'middleware' => ['api', 'auth:sanctum'],
])
```

Events are queued by default. Run a queue worker, or set
`QUEUE_CONNECTION=sync`. For Askr, point Laravel's `reverb` connection at it
(`REVERB_HOST`, `REVERB_PORT`) with the same app key and secret.

## Channels from the user

Laravel often broadcasts on channels named after the user, or the
workspace their token is for: `private-user.7`, `private-workspace.3`.
`.follow(..)` takes a fixed name. `.follow_user(..)` names the channel from
the signed-in user:

```rust
App::new().backend(
    Backend::chosen_at_sign_in()
        .user_route("/api/v1/me")              // { "user": { "id": 7 }, "workspace": { "id": 3 }, … }
        .revoke_route("/api/v1/token")
        .user_id_path("user.id")
        .broadcasting_from("/api/desktop/broadcasting")   // { "key": "…", "host": "…", "port": 443 }
        .follow_user("chat", "user.{user.id}", None)                                  // private-user.7
        .follow_user("workspace", "workspace.{workspace.id}", Some("/api/v1/issues")), // private-workspace.3
)
```

- **`{dotted.path}`** is filled from the user value, as `sign_in_with_token`
  was given it or `user_route` answered it: a string or a number. A
  placeholder the user doesn't have skips that channel, with a warning in
  the log. The others are still followed.
- **It's a private channel**, `private-` on the wire, authorized at the
  auth route as any other (`Broadcasting::auth_route`,
  `/api/broadcasting/auth` by default).
- **It's named again at each connection,** so after a switch the app
  listens on the new user's and workspace's channels, not the old ones.
- **Its events are `BackendEvent`s on the follow's name**, on
  `elyra:backend`, as for `.follow(..)`. With a resource, they re-run what
  read it too.

```js
import { onBackendEvent } from "@elyra/runtime";

onBackendEvent("chat", "MessagePosted", (data) => append(data.message));
onBackendEvent("workspace", null, () => refreshSidebar());
```

## Who else is here: presence

Two people open the same customer, one in the browser and one in the
desktop app. With Laravel's presence channels, each sees the other before
either saves ([RFC 0015](proposals/0015-presence.md)):

```rust
Backend::new("https://crm.example.com")
    .broadcasting(Broadcasting::pusher("app-key"))
    .presence(["customers.*"])              // the channels a window may join
```

```php
// routes/channels.php: the same rule Echo.join('customers.42') uses on the web
Broadcast::channel('customers.{id}', fn ($user, $id) =>
    $user->can('view', Customer::find($id))
        ? ['id' => $user->id, 'name' => $user->name, 'avatar' => $user->avatar_url]
        : false);
```

```svelte
<Card title={record.name}>
  {#snippet actions()}<Presence channel={`customers.${id}`} />{/snippet}
</Card>
```

- **A window joins** while something follows the channel: `<Presence>`, or
  the runtime's `presence(channel)` store (`$here.members`, `$here.me`,
  `$here.joined`). The app joins each channel once for all its windows,
  and leaves when the last one leaves, or closes.
- **The members** are Laravel's: each one's `id` and the `info` its channel
  rule returned. A user with two tabs is one member. `<Presence>` leaves
  the user out (`self` shows them).
- **Only listed channels.** A name `Backend::presence(..)` doesn't cover is
  refused (`denied`) before anything is sent. Laravel's rule still decides
  who gets in; a `false` leaves it unjoined, and the connection goes on.
- **Without a connection** (signed out, offline, unplugged in the
  inspector), nothing is joined and nobody is shown. The channels are
  joined again when it's back.
- **In Rust**, `ctx.get::<Presence>()` has `members(channel)` and
  `channels()`.
- **`make:resource --backend .. --presence`** puts a `<Presence>` on the
  detail view and the edit form, and prints both lines above.

### Who's editing

An edit form can say it's being edited, and show who else is:

```svelte
<Presence channel={`customers.${id}`} editing={changed} />
```

Ada changes a field in the desktop app; Grete, with the same customer open
in the browser, sees "Ada is editing" next to her avatar, and the other way
round. It's a whisper on the presence channel, as Echo sends one, so the web
half takes part with Echo alone:

```js
// The browser: say it, and hear it.
const channel = Echo.join(`customers.${id}`);
channel.whisper("editing", { editing: true });
channel.listenForWhisper("editing", (e, { user_id }) => markEditing(user_id, e.editing));
```

- **Information, not a lock.** Laravel never sees a whisper. Two people can
  still both save; the conflict check at save time
  ([RFC 0007](proposals/0007-offline-and-sync.md)) is what stops a lost
  update.
- **When it's said.** The app tells the channel when its first window
  starts editing and when its last one stops (`editing` back to `false`,
  or the form closing), not on each keystroke. Whispers aren't kept, so it
  says it again to someone who joins later, and after a reconnect.
- **Who said it.** A member counts as editing only when the server names
  them: Reverb adds the sender's `user_id` to a whisper on a presence
  channel, and only from a member, with its default
  `REVERB_APP_ACCEPT_CLIENT_EVENTS_FROM=members`. With `all`, it doesn't
  name the sender, and nobody shows as editing; with `none`, whispers are
  refused. On Pusher, enable client events for the app.
- **Askr's `--pusher`** doesn't pass whispers on (nor presence members).
- **The runtime** has it as `presence(channel).editing(true)`, while the
  store is subscribed; each member has `editing`. In Rust,
  `Presence::editing(window, channel, on)` and `editing_here(channel)`.
- **`make:resource --presence`'s edit form** passes `editing={changed}`:
  changed from the record as it was loaded.

### Following a colleague

Two colleagues going through the overdue invoices on a call: one clicks
the other's avatar, **Follow**, and their window goes where the other's
goes, without sharing a screen
([RFC 0042](proposals/0042-follow-a-colleague.md)).

```rust
Backend::new(url)
    .broadcasting(Broadcasting::pusher(key))
    .presence(["office", "customers.*"])     // `office`: everyone in the app
```

```php
// routes/channels.php: who's in the app, and what's shown of them
Broadcast::channel('office', fn ($user) => ['id' => $user->id, 'name' => $user->name]);
```

```svelte
<Presence channel="office" follow />
```

- **The leader is asked first**, in their focused window: "Grete wants to
  follow you", **Allow** or **Don't**. Nothing of their route is sent before
  they allow it; no answer in a minute is a no.
- **Only the route travels**, as a whisper on the channel
  (`client-route { route }`): when it changes, and every 30 seconds while
  someone follows. The follower's window goes there as the follower, with
  their own token and abilities, and only to one of the app's own routes.
- **It ends** when either presses **Stop**, the follower goes somewhere
  themselves, or either leaves the channel (closes the app, signs out,
  goes offline).
- **Routes kept back**: `following.share((route) => !route.startsWith("/settings"))`;
  the follower then sees "Ada is somewhere you can't follow" until she's
  back.
- **The runtime**: `presence(channel).follow(id)` (true once allowed),
  `$following` (whom this window follows, or null), `$followers` (who
  follows this user), `following.stop()`, `following.stopFollowers()`. In
  Rust, `Presence::follow`, `unfollow`, `answer`, `stop_followers`,
  `route`.
- **The whispers**, for a web half with Echo: `client-follow-ask { to }`,
  `client-follow-yes { to }` / `client-follow-no { to }`,
  `client-follow-stop { to }` and `client-route { route }`, acted on only
  when `to` is the user and Reverb names a member as the sender. Askr's
  `--pusher` doesn't pass whispers on.

## A window listens: private channels per record

Laravel often broadcasts on a channel per record: an agent's run on
`private-task.{ulid}`, a model on `private-App.Models.Task.{id}`. The app
can't list those when it's built. A window listens to one while it shows
that record ([RFC 0023](proposals/0023-window-channels.md)), as it joins a
presence channel:

```rust
Backend::chosen_at_sign_in()
    .broadcasting_from("/api/desktop/broadcasting")
    .listen(["task.*"])                     // the private channels a window may listen to
```

```php
// routes/channels.php: the same rule Echo.private('task.01JD…') uses on the web
Broadcast::channel('task.{task}', fn ($user, Task $task) =>
    $user->workspaces->contains($task->workspace_id));
```

```svelte
<script>
  import { listen, listening } from "@elyra/runtime";
  let { run } = $props();
  let output = $state("");

  // listen(..) returns its unsubscribe: the effect's cleanup.
  $effect(() => listen(`task.${run.id}`, (data, e) => {
    if (e.event === "RunOutput") output += data.chunk;
  }));
  const live = $derived(listening(`task.${run.id}`));
</script>

{#if !$live.joined}<small>Not live</small>{/if}
```

- **A window listens** with the runtime's `listen(channel, handler)`, or
  `listen(channel, "RunOutput", handler)` for one event; the handler gets
  `(data, event)`, as `onBackendEvent`'s does, and `listen` returns its
  unsubscribe. The `listening(channel)` store has `$live.joined` and
  `$live.last`, the last event. The app subscribes to each channel once
  for all its windows and components, and unsubscribes when the last one
  stops, or its window closes.
- **Only listed channels.** A name `Backend::listen(..)` doesn't cover is
  refused (`denied`) before anything is sent. `private-` is added on the
  wire; don't write it.
- **Authorized as a follow is,** at the broadcasting auth route, as the
  signed-in user. Laravel's rule decides: a `false` (its `403`) leaves the
  channel unjoined, logged, and the connection goes on.
- **Only the windows listening** hear its events, on `elyra:backend`, as
  `BackendEvent { channel: "task.01JD…", event, data }`. They aren't domain
  events, and re-run no live query. `onBackendEvent("task.01JD…", ..)` hears
  them too, in a window that listens.
- **Without a connection** (signed out, offline, unplugged in the
  inspector), nothing is joined, and `$live.joined` is `false`. A
  reconnect, another workspace's token and another server (a
  [switch](#signed-in-to-more-than-one-server)) each subscribe again, with
  that token and that server's auth. Events sent meanwhile are lost: when
  `joined` comes back, read what the window shows again.
- **In Rust**, `ctx.get::<Listening>()` has `channels()`, `joined(channel)`
  and `state(channel)`. `Capability::Listen` covers the route; a window
  limited by [RFC 0016](proposals/0016-window-capabilities.md) needs it.

## Working offline

With no network, on a train or while the server is deployed, an app can keep
showing what it last read ([RFC 0007](proposals/0007-offline-and-sync.md)):

```rust
App::new()
    .database("sqlite://app.db?mode=rwc")        // where the copy lives
    .backend(Backend::new("https://crm.example.com").offline())
```

- **Reads:** each successful `GET` keeps its answer, per user, URL and query.
  A `GET` that gets no answer returns that copy instead of an `offline`
  error; one never read before is still `offline`. No command changes.
  `Response::stale_since()` says when the copy was made. `.no_offline()` on a
  request keeps it out: a one-time code, a big report.
- **The connection state:** no answer means offline. While offline, reads
  answer from the copy at once, and Laravel's health route (`/up`,
  `.health_route(..)`) is probed every 1 s, backing off to 30 s. Any answer,
  from the probe, any request or broadcasting reconnecting, means online
  again, and every live query that read from the backend re-runs. The state
  is on `elyra:connection` (`{ state: "online" | "offline", since }`) and
  `Backend::connection()`.
- **Trying it:** in a debug build, the [inspector](inspector.md#trying-the-app-offline)'s
  **Simulate offline** unplugs the backend without stopping Laravel; the
  state then carries `simulated: true`.
- **Whose copy:** it's kept in `elyra_backend_cache` in the app's database,
  created on first use, with the server, the user and the URL hashed. It's
  kept per user and per server, only while signed in, and cleared when the
  user signs out or someone else signs in. An expired sign-in keeps it for
  the same user. Signed in to [several servers](#signed-in-to-more-than-one-server),
  each keeps its own; with [`.offline_scope_path(..)`](#a-copy-per-workspace),
  so does each workspace. It's capped at
  100 MiB (`.offline_cache_limit(..)`, oldest first), and an answer over
  2 MiB isn't kept.

### Writes: the outbox

A write marked `.queue_offline()` that gets no answer waits in the outbox
instead of failing:

```rust
#[command]
async fn customers_store(ctx: Ctx, input: CustomerInput) -> Result<Customer> {
    let customer: Customer = ctx
        .get::<Backend>()
        .post("/api/customers")
        .body(&input)
        .queue_offline()
        .resource()
        .await?;                     // no answer: Err(BackendError::Queued(id)), kind "queued"
    ctx.dispatch(CustomerCreated { customer: customer.clone() }).await?;
    Ok(customer)
}
```

- **`queued` is an error kind, not a value.** The command's types stay what
  they are, and the code after the write runs only when the write really
  happened. The frontend gets kind `queued` and says "Saved, it will be sent
  when you're back online".
- **Sent in order, once.** When the server is back, writes go one at a time,
  oldest first, each with the `Idempotency-Key` it was first tried with. While
  earlier writes wait, a new one waits behind them, even online. Without
  `.queue_offline()` a write fails with `offline` as before: a payment
  shouldn't go later by accident.
- **The server's answer**, when it's sent:
  - A `2xx` dispatches `OutboxSent { id, method, path, status, body }`, and
    the lists re-run.
  - A `422`, `403`, `404` or another refusal moves the write aside, with the
    server's message and errors per field, and dispatches `OutboxFailed`. The
    next writes go on. A `404` on a `DELETE` counts as sent.
  - A `401` waits, untried, until the same user signs in again.
  - No answer, a `5xx` or a `429` is tried again with backoff (1 s up to
    5 minutes, or the server's `Retry-After`), and the rest wait behind it.
- **`Outbox`** (`ctx.get::<Outbox>()`): `pending()`, `failed()`, `items()`,
  `retry(id, Some(fixed_body))`, `discard(id)`, `flush()`. The counts are on
  `elyra:connection` as `pending` and `failed`.
- **Signing out** with writes waiting or refused is refused with kind
  `pending_changes`, since they'd be lost. `Auth::sign_out_discarding()`
  signs out anyway.
- It's kept in `elyra_outbox` and `elyra_outbox_failed`, per user, created on
  first use. It survives a restart, and the token is never stored there.

### In the frontend

```svelte
<script>
  import { connection, outbox, auth } from "@elyra/runtime";
</script>

{#if $connection.state === "offline"}
  <p>Offline since {new Date($connection.since).toLocaleTimeString()}
     — {$connection.pending} change(s) waiting</p>
{/if}

{#each $outbox.filter((w) => w.status === "failed") as w}
  <p>{w.method} {w.path}: {w.error}</p>
  {#if w.reason === "conflict"}
    <button on:click={() => outbox.keepMine(w.id)}>Keep mine</button>
    <button on:click={() => outbox.takeTheirs(w.id)}>Take theirs</button>
  {:else}
    <button on:click={() => outbox.retry(w.id, fixedBody)}>Send again</button>
    <button on:click={() => outbox.discard(w.id)}>Discard</button>
  {/if}
{/each}
```

- `connection` is `{ state, since, pending, failed }`. It's always `online`
  for an app without `.offline()`.
- `outbox` lists the writes, oldest first: `{ id, method, path, body, status,
  attempts, error, errors, reason, createdAt }`. `errors` are per field, as a
  `ValidationError` has them.
- A save that answers kind `queued` worked: "Saved, it will be sent when
  you're back online".
- `auth.signOut()` rejects with kind `pending_changes` while writes wait.
  Ask the user, then `auth.signOutDiscarding()`. Signed in to several
  servers, `auth.signOutOf(server)` and `auth.signOutOfDiscarding(server)`
  do the same for one.

The page goes through `/__auth/outbox` (`Capability::Auth`). It can list,
retry, resolve and discard writes, and a retry may change the body only. It
can't add a write, change one's method or path, or see the token.

### Conflicts

By default the last write wins, as in Laravel: Ada's update, sent once she's
back online, overwrites what Bob changed meanwhile. Where that's wrong, a
write carries a precondition:

```rust
backend.put(format!("/api/customers/{id}"))
    .body(&input)
    .unless_changed_since(&customer.updated_at)   // If-Unmodified-Since
    .queue_offline()
```

The server checks it and answers `412` when the record changed, and `409`
means the same. Online, that's `BackendError::Conflict`, kind `conflict`.
From the outbox, the write is refused with `reason: "conflict"`, and the user
chooses between two resolutions:

- `outbox.keep_mine(id)` sends it again without the precondition.
- `outbox.take_theirs(id)` drops it and re-reads the record.

On the Laravel side it's one line in the controller:

```php
abort_if($request->hasHeader('If-Unmodified-Since')
    && $customer->updated_at->gt(Carbon::parse($request->header('If-Unmodified-Since'))), 412,
    'Someone changed this customer meanwhile.');
```

### Shown at once

A write marked `.optimistic()` shows in every window before the server
answers ([RFC 0039](proposals/0039-optimistic-writes.md)):

```rust
#[command(can = "customers.update")]
async fn customers_update(ctx: Ctx, id: i64, input: CustomerInput) -> Result<Customer> {
    Ok(ctx.get::<Backend>()
        .put(format!("/api/customers/{id}"))
        .body(&input)
        .optimistic()
        .queue_offline()
        .resource()
        .await?)
}
```

- **For a `PUT`, `PATCH` or `DELETE` to a record** (`/api/customers/42`,
  `/api/customers/42/notes/7`). A `POST` that creates one isn't: where it
  goes in a sorted, filtered list is the server's to say.
- **At once.** When the command sends it, the live queries that read the
  record or its lists re-run from the offline copy with the write applied,
  without asking the server. It needs `.offline()`: without the copy, the
  change shows when the server answers (and the log says so once).
- **Applied to every read** of that record and its lists while it's on its
  way or waits in the outbox, from the server or from the copy, so a
  re-read doesn't flicker back: the record's fields (in `data` too), the
  item in a list (matched by its key, `.record_key(..)` if it's another), a
  `DELETE` taking the item out and `total` down by one. **Only the fields
  the record already has** change: `password` isn't added, `updated_at`
  stays the server's. When the body isn't the record's shape,
  `.optimistic_with(&fields)` says what changes.
- **Yes** from the server: the lists re-run from the server, as after any
  write. **No** (`422`, `403`, `404`, `409`, `412`): it's no longer
  applied, and every window shows the record as the server has it; the
  error is the command's, or the outbox's. **No answer**, with
  `.queue_offline()`: it waits in the outbox and stays shown, across a
  restart, until it's sent or refused.
- The offline copy stays what the server said: a write is applied when a
  read is answered, never stored.

`make:resource --backend` generates it on the update (`.optimistic_with(&input)`)
and delete commands. In the frontend, `$pending` says which records have a
change not yet sent, per resource path:

```svelte
<script>
  import { pending } from "@elyra/runtime";
</script>

<!-- { customers: [42], "customers/42/notes": [7] } -->
<Table page={customers} bind:query columns={["name"]} pending={$pending.customers} />
```

`<Table pending>` puts a small dot on those rows, "Not sent yet"
([Table](ui/table.md#rows-not-yet-sent)).

### Idempotency on the Laravel side

A middleware answers a repeated key from its record, so a write that reached
the server before the connection dropped isn't made twice. It goes after
`auth:sanctum`, so it knows whose key it is, and it remembers only writes that
happened. A refused write sent again (fixed, or "keep mine") carries a new key
anyway:

```php
// routes/api.php
Route::middleware(['auth:sanctum', Idempotent::class])->group(function () { /* … */ });

// app/Http/Middleware/Idempotent.php: a write that happened, answered again for 24 h per key and user
public function handle(Request $request, Closure $next)
{
    $key = $request->header('Idempotency-Key');
    if (! $key || $request->isMethodSafe()) {
        return $next($request);
    }
    $cacheKey = 'idempotency:'.$request->user()?->id.':'.$key;
    if ($seen = Cache::get($cacheKey)) {
        return response($seen['body'], $seen['status'], ['Content-Type' => 'application/json']);
    }
    $response = $next($request);
    if ($response->isSuccessful()) {
        Cache::put($cacheKey, ['status' => $response->getStatusCode(), 'body' => $response->getContent()], now()->addDay());
    }
    return $response;
}
```

## Laravel's notifications

What `$user->notify(..)` sends through the `database` and `broadcast`
channels reaches the desktop: a notification in the OS, the unread count on
the app's icon, and a list in the app, read once wherever the user reads it
([RFC 0008](proposals/0008-laravel-notifications.md)):

```rust
App::new().backend(
    Backend::new("https://crm.example.com")
        .broadcasting(Broadcasting::pusher(key))
        .notifications(),   // App.Models.User.{id}, and /api/notifications
)
```

```php
class InvoicePaid extends Notification
{
    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => 'Invoice paid', 'body' => "Invoice 7 was paid.", 'url' => '/invoices/7'];
    }
}
```

- **Heard** on the signed-in user's private channel, Laravel's
  `App.Models.User.{id}` (`.notifications_channel(..)` for another),
  authorized by the backend like any private channel. Signing in as someone
  else follows theirs. Each one is a `NotificationReceived` (a domain event
  with the `Notification` and how it's `Presented`) and is sent to the
  windows on `elyra:notification`. It needs `.broadcasting(..)`, and the app
  won't start without it.
- **Shown:** `title`, `body` and `url` from what `toArray` returned, by
  convention, or `.present_notifications(|n| Presented { .. })`. With no
  window of the app in front, the OS shows it (the `system` feature; on macOS
  a bundled app). With one in front, it's for the app to toast
  (`e.shown === "toast"`). `.notification_previews(false)` shows only "New
  notification", for a locked screen.
- **Clicked:** the app comes forward, the notification is read, and its
  `url` opens when it's a path in the app (`/invoices/7`). A full URL is
  never opened by a click. The app's own listener can open one: it's a
  `NotificationClicked`, also on `elyra:notification-clicked`.
- **Counted:** the unread count, the server's, is on the dock (macOS), the
  launcher (Linux), or the taskbar button (Windows), and on the tray
  ([beside its icon, or a dot on it](tray.md#the-unread-count)).
  `.notification_badge(false)` turns that off, and signing out clears it.
- **Listed and read:** `Notifications::refresh()` reads `GET
  /api/notifications`, Laravel's paginator with `unread` beside it, and
  `more()` reads the next page. `mark_read(id)` and `mark_all_read()` count
  down at once and post to `/{id}/read` and `/read-all`, through the outbox
  when offline. What was read here stays read until the server shows it
  read too. The list is read again when a window gets focus, and when the
  web broadcasts `NotificationsRead`.
- **Missed** while offline or closed: when the connection is back, or at the
  start, what came meanwhile is shown, one as itself, more as "4 new
  notifications" that opens `/notifications`. A user's first sign-in on a
  machine shows nothing. The newest one listed is kept in the `Store`.

### Acting from the notification

A notice in the OS can carry the app's own buttons
([RFC 0103](proposals/0103-act-from-the-notification.md)): *Approve* on an
approval's, pressed without the app coming forward.

```rust
App::new().notification_actions(
    NotificationActions::new().on("approval:invoices", "approve", "Approve", |ctx, notice| async move {
        invoices_approve::run(ctx, notice.record_id()?).await.map(|_| ())
    }),
)
```

- **The app's, by the notice's kind:** `kind` is its data's `action`
  (`approval`), else its `type`; `approval:invoices` is one model's only.
  The server's data picks the kind and the record (`notice.record()`,
  `record_id()`, `model()`), and never names what runs.
- **Pressed,** the handler runs in the background as the signed-in user
  (nothing, when nobody is); done, the notice is read; failed, a notice of
  its own says "Couldn't approve" and why, its click opening the first's.
- **At most two buttons a notice,** what macOS shows without a menu; on
  macOS and Linux. On Windows, and anywhere without buttons, the click
  opens the record as before.
- **In tests,** `Notifier::fake()` has `buttons(index)` and
  `press(index, id)`.

`make:resource --backend --approval` writes `{plural}_notices(actions)`
with *Approve* for its model, and prints the line for the `App`.

The Laravel side is the `notifications` table (`php artisan
make:notifications-table`), a `NotificationController` with `index`, `read`
and `readAll`, its routes under `auth:sanctum`, and a `NotificationsRead`
event broadcast `->toOthers()` when the web reads them. `rata
make:notifications` prints all of it; `scripts/laravel-backend.sh` has it
working.

In the frontend:

```svelte
<script>
  import { notifications, onNotification, toast } from "@elyra/runtime";
  onNotification((e) => e.shown === "toast" && toast(e.presented.title));
</script>

<a href="#/notifications">Notifications {$notifications.unread}</a>
{#each $notifications.items as n (n.id)}
  <button onclick={() => notifications.markRead(n.id)}>{n.data.title}</button>
{/each}
```

Or the [`<NotificationBell>`](ui/notification-bell.md) from `@elyra/ui`:
the unread count on a bell, and the newest in a panel beside it.

The `notifications` store (`{ unread, items, hasMore }`) is read from the
server when first subscribed, then kept up to date, with `refresh()`,
`more()`, `markRead(id)` and `markAllRead()`. While it's subscribed, a click
on a notification in the OS opens its path in the app. `onNotificationClicked`
hands a click to the app. It all goes through `/__auth/notifications*`
(`Capability::Auth`): the page may read the list and mark it read, nothing
else.

### `rata make:notifications`

It writes `app/src/resources/notifications/` and lists it in the resource
registry:

- the page at `#/notifications`, with Mark all read, More, and the offline
  banner;
- a nav item with the unread count. `rata new` renders a nav item's `count`
  since 0.15, and rata prints the lines for an older `App.svelte`;
- toasts while the app is in front, and the click that opens a page, set up
  once for the whole app.

It prints the Laravel side, and the `.notifications()` hint until `main.rs`
has it.

## What the user may do

Laravel decides what each user may do: a policy, a Gate, or
spatie/laravel-permission's roles. `.abilities()` brings that list to the
desktop ([RFC 0010](proposals/0010-laravel-abilities.md)):

```rust
App::new().backend(Backend::new(url).abilities())   // GET /api/abilities

let abilities = ctx.get::<Abilities>();
if abilities.allows("customers.export") { /* … */ }
```

- After sign-in the app reads `GET /api/abilities` as the user: a list of
  strings (`["customers.view", "invoices.*"]`, a trailing `*` covering a
  namespace), or the same inside `{ "data": … }`. Signing out forgets it.
- Before the list has been read, and signed out, the user has none.
- With `.offline()`, the list is part of the user's offline copy, so it holds
  while the server can't be reached.

The list stays current. It's read again when a window gets focus and when
the connection comes back, and at once when Laravel broadcasts
`AbilitiesChanged` on the user's private channel (`App.Models.User.{id}`,
followed with `.broadcasting(..)` whether or not notifications are on):

```php
// elyracode/elyra-backend does this for spatie's role and permission events
// (with `permission.events_enabled`); for anything else:
broadcast(new \Elyra\Backend\Events\AbilitiesChanged($user));
```

A live command that asks `abilities.allows(..)` re-runs when the list
changes.

In the frontend, `$can(..)` hides what the user can't do:

```svelte
<script>
  import { can, abilities } from "@elyra/runtime";
</script>

{#if $can("customers.delete")}
  <button onclick={remove}>Delete</button>
{/if}
```

`$can` is `false` until the list is read and while signed out; `$abilities`
is the list itself (`{ loaded, abilities }`), and `abilities.refresh()` reads
it again. The page can read the list and ask for it again
(`/__auth/abilities`, `Capability::Auth`), never set it. An app without
`.abilities()` answers `["*"]`: its own grants are all there is, and the
shell enforces them.

A command with `#[command(can = "customers.delete")]` then runs from the
frontend only when the app grants the ability (`allow_ability`, as always)
**and** the user has it. Otherwise it's refused at once with kind `denied`,
the kind Laravel's `403` has, without a request, and, offline, without being
queued to fail later. The app's own missing grant stays `forbidden`. Rust
callers (jobs, providers, `TestApp::invoke`) aren't gated.

```php
// routes/api.php (elyracode/elyra-backend), inside auth:sanctum
Route::elyraAbilities();   // GET /api/abilities
```

`Route::elyraAbilities()` answers the user's spatie/laravel-permission
permissions (their roles' included) when the package is installed, and
otherwise every ability in `config('elyra.abilities')` the Gate allows them
(`php artisan vendor:publish --tag=elyra-config`). Any route that answers a
list of strings works too.

Per record, Laravel's policies can say more than a flat list: an API
Resource may add `can`, which the generated views prefer:

```php
'can' => [
    'update' => $request->user()->can('update', $this->resource),
    'delete' => $request->user()->can('delete', $this->resource),
],
```

## The app's assistant

An app with an assistant ([RFC 0011](proposals/0011-in-app-assistant.md))
reaches Claude through Laravel, so no key is in the app. Laravel adds its key
and decides what may be asked:

```rust
App::new()
    .backend(Backend::new(url).abilities().assistant())   // POST /api/elyra/assistant/v1/messages
    .assistant(Assistant::new().allow_abilities(["customers.*"]))
```

```php
// routes/api.php (elyracode/elyra-backend), inside auth:sanctum
Route::elyraAssistant();
```

```dotenv
ANTHROPIC_API_KEY=sk-ant-…
# optional
ELYRA_ASSISTANT_MAX_TOKENS=4096
ELYRA_ASSISTANT_PER_MINUTE=30
ELYRA_ASSISTANT_STREAM=true
ELYRA_ASSISTANT_CODE_EXECUTION=false
ELYRA_ASSISTANT_WEB_SEARCH=false
```

- The desktop sends the Messages API's body with the user's Sanctum token.
  Signed out, the assistant can't be used ("Sign in to use the assistant.").
- Laravel answers only for the models in `config('elyra.assistant.models')`
  (`claude-sonnet-5-6` and, for desktops not yet upgraded,
  `claude-sonnet-5-5` by default), lowers `max_tokens` to its cap, refuses
  Claude's own server tools, and allows `per_minute` requests per user. With
  `ELYRA_ASSISTANT_CODE_EXECUTION=true` it passes code execution, for the
  assistant's [code mode](assistant.md#code-mode) (RFC 0027): the server's
  owner decides that the results of code's calls may go through Anthropic's
  sandbox, kept up to 30 days, outside zero data retention. With
  `ELYRA_ASSISTANT_WEB_SEARCH=true` it passes web search, for the
  assistant's [web search](assistant.md#searching-the-web): what the user
  asks goes into Anthropic's search. A
  refusal is the Messages API's error shape, which the desktop shows. The
  tool loop stays on the desktop: its tools are the app's commands.
- **Streaming** ([RFC 0018](proposals/0018-assistant-streaming.md)): a
  request with `stream: true` is passed through as Claude writes it, as
  `text/event-stream` with `X-Accel-Buffering: no`, so nginx doesn't hold
  it. The usage is read off the stream for `AssistantUsed`. A server that
  buffers anyway (a proxy in front, a PHP server that doesn't flush) can
  set `ELYRA_ASSISTANT_STREAM=false`: the desktop then asks for each answer
  whole. **Askr** (1.9.2) holds a streamed response until it's done: the
  answer arrives right, but at once. Set `ELYRA_ASSISTANT_STREAM=false` there
  until it passes streams on.
- Each answered request dispatches `Elyra\Backend\Events\AssistantUsed`
  (the user, the model and the tokens, never the prompt), to keep a record
  of who used how much. `$inputTokens` is the whole prompt;
  `$cacheReadTokens` and `$cacheWriteTokens` are the parts of it that
  [prompt caching](ai.md#prompt-caching) read back and kept, which are
  priced apart. The assistant
  [uses it](assistant.md#the-conversation) unless the app turns it off. A
  package older than 0.74.0 leaves both parts out of `$inputTokens`, so
  update it before the desktop.
- [Attachments](ai.md#attachments) go through here in the request's body,
  a third larger than the file. PHP's `post_max_size` (8 MB by default) and
  the web server's own limit decide how large.
- `.assistant_route(..)` moves the route.

Without `.assistant()`, the assistant uses the user's own key from the
keychain (`/__assistant/key` keeps it, write-only, with `SecretsProvider`),
and then the container's `elyra::ai::Ai` (`AiProvider`, from
`ANTHROPIC_API_KEY`). `/__assistant/source` says which is in use.

## Speech to text

What the user says into [the microphone](microphone.md) becomes text
through Laravel, so no key is in the app ([RFC 0032](proposals/0032-microphone.md)):

```rust
App::new()
    .microphone("Notes uses the microphone to let you dictate.")
    .backend(Backend::new(url).transcription())   // POST /api/elyra/transcription/v1/audio/transcriptions
```

```php
// routes/api.php (elyracode/elyra-backend), inside auth:sanctum
Route::elyraTranscription();
```

```dotenv
OPENAI_API_KEY=sk-…
# optional
ELYRA_TRANSCRIPTION_MAX_KB=25600
ELYRA_TRANSCRIPTION_PER_MINUTE=20
```

- The desktop sends OpenAI's transcription request (multipart: `file`,
  `model`, `language`) with the user's Sanctum token. Laravel passes it on
  with its key, and the answer back as it came.
- Laravel answers only for the models in
  `config('elyra.transcription.models')` (`whisper-1`,
  `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`), files up to `max_kb`,
  and `per_minute` requests per user. A refusal is OpenAI's error shape.
- Each answered request dispatches `Elyra\Backend\Events\TranscriptionUsed`
  (the user, the model and the file's size, never the audio or the text).
- `.transcription_route(..)` moves the route.

## Files

Attach a file the user chose, and Laravel gets it as an upload
([RFC 0009](proposals/0009-files.md)):

```rust
use elyra::files::ChosenFile;

#[command(can = "customers.update")]
async fn customers_attach(ctx: Ctx, id: i64, file: ChosenFile) -> elyra::Result<Attachment> {
    Ok(ctx.get::<Backend>()
        .post(format!("/api/customers/{id}/attachments"))
        .attach("file", &file)          // streamed from disk
        .field("note", "Signed copy")
        .max_size(20 * 1024 * 1024)     // optional: refused here, before sending
        .json()
        .await?)
}
```

```ts
const [file] = await dialog.open({ filters: [{ name: "PDF", extensions: ["pdf"] }] });
if (file) await commands.customersAttach({ id: 7, file });
```

```php
public function store(Request $request, Customer $customer)
{
    $request->validate(['file' => ['required', 'file', 'mimes:pdf', 'max:20480']]);

    return $customer->attachments()->create([
        'path' => $request->file('file')->store('attachments'),
        'name' => $request->file('file')->getClientOriginalName(),
    ]);
}
```

- **A `ChosenFile`** is what the frontend hands over from a dialog or a drop
  ([a file the user chose](system.md#a-file-the-user-chose)); Rust code can
  attach any path it knows, or bytes with `.attach_bytes(..)`.
- **Laravel's `422`** on the file (`mimes`, `max`) is a validation error on
  its field, like any other. **A `413`**, from nginx's `client_max_body_size`
  or PHP's `post_max_size` before Laravel sees the request, is one too: "The
  file is too large for the server."
- **`PUT`, `PATCH` and `DELETE` with a file** are sent as a `POST` with
  `_method`, because PHP reads files only from a `POST`. Laravel routes it as
  the method named.
- **Retries**: `.idempotent()` adds an `Idempotency-Key` (the
  [`Idempotent` middleware](#idempotency-on-the-laravel-side) honours it), so
  `.retry(..)` may send it again; the file is read again from the start.
- **The timeout** is the time without progress, 30 s unless `.timeout(..)`
  says otherwise: a large file on a slow line isn't cut off while it moves.

Downloads go to disk, never all into memory:

```rust
// To where the user chose in a save dialog (a ChosenFile of kind `save`):
let saved = backend.get(format!("/api/invoices/{id}/pdf")).download_to(&to).await?;

// Into a folder the user chose (kind `folder`), under the server's name:
let saved = backend.get("/api/exports/42").download_into(&folder).await?;

// Into the Downloads folder:
let saved = backend.get("/api/exports/42").download().await?;

// A signed URL the API returned (S3's temporaryUrl), fetched without the token:
let saved = backend.download_url(url).download_into(&folder).await?;
```

```php
Route::get('/invoices/{invoice}/pdf', fn (Invoice $invoice) =>
    Storage::download($invoice->pdf_path, "Invoice {$invoice->number}.pdf"));
```

- The name comes from `Content-Disposition` (what `Storage::download`'s second
  argument sets), cleaned: it can't leave the folder, isn't hidden, and is
  numbered when taken (`Invoice 7 (1).pdf`).
- A download is written to a `.part` file and renamed when complete. It's
  marked as downloaded from the internet (quarantine on macOS, the Mark of the
  Web on Windows), so the OS checks it before it's opened. Nothing is opened
  by itself.
- `download_to` needs a `ChosenFile` from a save dialog, and `download_into`
  one of a folder: a file the user picked to read isn't overwritten.
- A download isn't kept as the offline copy.

### Uploads while offline

`.queue_offline()` works for an upload too. With no answer, it waits in the
[outbox](#writes-the-outbox) with a **copy** of its files, in the app's data
folder (`elyra-outbox-files`), so what's sent later is what the user
attached, even if they move, change or delete the original meanwhile:

```rust
backend.post(format!("/api/customers/{id}/attachments"))
    .attach("file", &file)
    .queue_offline()
    .json()
    .await?;   // offline: Err, kind `queued`, and it's sent once the server is back
```

- It's sent once, with its `Idempotency-Key`, in order with the other
  writes, and its copy is removed when it's sent or discarded. A refused
  one keeps its copy until it's retried or discarded; it's retried as it
  was (attach the file again to change it).
- `Backend::offline_upload_limit(bytes)` caps the copies a user's queued
  uploads may keep (500 MB by default). Over it, the upload isn't kept: it's
  the `offline` error instead. `Backend::offline_upload_folder(path)` puts
  them elsewhere.
- The copies are per user, and go with the outbox when the user signs out
  discarding their changes.
- `transfers` lists a waiting upload as `queued`; cancelling it takes it out
  of the outbox. The outbox's list shows its fields and each file by name.

### Transfers

Every upload and download is in `Transfers` while it runs, and for a minute
after: its name (or `.label(..)`), how many bytes so far, the total, and
whether it's running, done, failed or cancelled. It's published on
`elyra:transfers`. `Transfers::cancel(id)` stops one: the command that
started it gets an error of kind `cancelled`, and a download leaves no
`.part` file behind.

```rust
let transfers = ctx.get::<Transfers>();
for t in transfers.list() {
    println!("{} {}/{:?} {:?}", t.name, t.sent, t.total, t.state);
}
```

In the frontend it's the `transfers` store:

```svelte
<script>
  import { transfers } from "@elyra/runtime";
</script>

{#each $transfers.filter((t) => t.state === "running" || t.state === "queued") as t (t.id)}
  <div class="transfer">
    {t.direction === "upload" ? "↑" : "↓"} {t.name}
    {#if t.state === "queued"}waiting for the network{:else if t.total}{Math.round((t.sent / t.total) * 100)} %{/if}
    <button onclick={() => transfers.cancel(t.id)}>Cancel</button>
  </div>
{/each}
```

The page can list transfers and cancel one (through `/__auth/transfers`, so
with `Capability::Auth`), nothing else.

### Edit it in its own app

A file on a record (the contract, the budget, the drawing) can be opened in
the user's own app for it, Excel, Word, Preview, and sent back each time
they save ([RFC 0038](proposals/0038-edit-externally.md)). Needs the
`system` feature beside `backend`.

```rust
#[command(can = "attachments.update")]
async fn attachments_edit(ctx: Ctx, id: i64) -> elyra::Result<Editing> {
    Ok(ctx.get::<Backend>()
        .edit(format!("/api/attachments/{id}/file"))   // downloaded, opened in its app
        .only(["docx", "xlsx", "pdf"])                // optional
        .open()
        .await?)
}
```

- **`.open()` downloads the file** into a folder of the app's own (`editing`
  in its data folder; `Backend::editing_folder(..)` for another), one per
  server and user, under the server's name, so the editor's title bar shows
  "Contract Acme.docx". Then it's opened with the OS's default app for it.
  Opening the same file again opens the copy that's there, with whatever
  is unsaved in it.
- **A save is noticed** once a second (the file's size and modified time),
  sent once the file is still, and only if its content changed: an editor
  that touches the file without changing it sends nothing. It's a `PUT` to
  the same path, as a `POST` with `_method` (PHP takes a file only with a
  `POST`), the file as `file`. `.save_back(path)` sends it elsewhere,
  `.save_back_with(Method::Post, path)` as a `POST`, for a server that
  keeps each save as a version.
- **Checked against its version.** The download's `Last-Modified` (or its
  `ETag`) is sent with the save as `If-Unmodified-Since` (or `If-Match`),
  and the save's answer moves it on: `Last-Modified`, the `ETag`, or
  `updated_at` in its JSON. Someone else's change meanwhile is a `412`, and
  the editing a **conflict**: **keep mine** sends it again without the
  check; **take theirs** downloads the server's version **beside** the
  user's file ("Contract Acme (from the server).docx") and opens it, never
  over a file that may be open in Word. Further saves wait behind a
  conflict.
- **No answer, and it waits.** Only the last save waits, and it's tried again
  every 15 seconds. The editing is its own outbox: it works without
  `Backend::offline()`.
- **Signing out is refused** (`pending_changes`) while a save hasn't reached
  the server, as for the outbox; `sign_out_discarding()` drops it. Once
  signed out, every editing of that server ends and its folder goes.
- **An editing outlives the app.** It's kept beside its file, and a file
  saved while the app wasn't running is sent at the next start, checked
  against its version. One with no change for seven days, and nothing
  waiting, ends at the start after.

Never a program: a file whose name is executable (`.exe`, `.app`, `.sh`, …,
as `shell.openExternal` refuses) or opens something else (`.lnk`, `.url`,
`.webloc`, `.html`, `.svg`, …) is refused before it's opened, and
`.only([..])` narrows it to the kinds the app knows. The download is marked
as one, as every download is: on Windows, Office opens it in Protected View
and the user presses **Enable Editing** once.

On the Laravel side, the `GET` answers with the file (`Storage::download`
and `response()->file(..)`; `->setLastModified($model->updated_at)` gives
the version), and the `PUT` checks it. `elyracode/elyra-backend` has a
trait for the check:

```php
use Elyra\Backend\Concerns\ChecksUnmodifiedSince;

class Attachment extends Model
{
    use ChecksUnmodifiedSince;
}

Route::put('/attachments/{attachment}/file', function (Request $request, Attachment $attachment) {
    abort_if($attachment->changedSince($request), 412, 'Someone changed it meanwhile.');
    $request->validate(['file' => ['required', 'file', 'max:51200']]);
    $attachment->replaceFile($request->file('file'));

    return response()->json($attachment)->setLastModified($attachment->updated_at);
});
```

In the frontend, the `editing` store lists them, and the page acts on one
by its id, never a path:

```svelte
<script>
  import { editing } from "@elyra/runtime";
</script>

{#each $editing as e (e.id)}
  <div class="editing">
    {e.name}
    {#if e.state === "saved"}saved {new Date(e.savedAt).toLocaleTimeString()}
    {:else if e.state === "waiting"}waiting: {e.error}
    {:else if e.state === "conflict"}
      changed on the server too
      <button onclick={() => editing.keepMine(e.id)}>Keep mine</button>
      <button onclick={() => editing.takeTheirs(e.id)}>Take theirs</button>
    {/if}
    <button onclick={() => editing.show(e.id)}>Open</button>
    <button onclick={() => editing.finish(e.id)}>Done</button>
  </div>
{/each}
```

`editing.reveal(id)` shows its folder in Finder or Explorer. In Rust it's
`Editings` in the container: `list()`, `show`, `reveal`, `finish`,
`keep_mine`, `take_theirs`, and `path(id)` for the app's own tests.

## `make:resource --backend`

```bash
rata make:resource Customer --backend /api/customers --generate name:string email:email 'phone:string?'
```

It makes the same resource as `--generate`, with the same screens, types,
abilities and events. The difference is that its commands call the API:

- `index` sends `search`, `filters` (a typed `CustomerFilters`, as PHP reads
  it), `sort`, `direction`, `page` and `per_page` as the query; the
  controller answers it with [`elyraList`](#lists-searched-filtered-and-totalled).
- `show`, `store`, `update` and `destroy` are one request each.

The model is a plain serde struct, with Laravel's ISO timestamps. There's no
migration or seeder, because the table is the server's. Validation is the
server's too: a `422` lands in the form, per field. The tests run against an
`HttpFake`.

The resource follows its channel. Its `mod.rs` has
`FOLLOWS = &[("customers", commands::PATH)]`, the registry gathers them all,
and the app listens with
`.broadcasting(Broadcasting::pusher(key)).follow_all(resources::follows())` on
its `Backend`. A generated test broadcasts through a `PusherFake` and watches
the open list re-run.

It works offline once the app has `.offline()`, and rata's hint says so:

- Its reads need nothing.
- `store`, `update` and `destroy` are marked `.queue_offline()`.
- `outbox_sent` dispatches the resource's `Created`, `Updated` or `Deleted`
  event once a write saved offline reaches the server. The registry gathers
  them, and the app wires it once with `.listen(resources::outbox_sent)`.
- The list shows an offline banner and the writes waiting, and those the
  server refused, with Fix, Keep mine / Take theirs and Discard. The form
  opens a refused write with the server's errors, and says "Saved, it will be
  sent" for kind `queued`.
- A generated test saves with no network and checks it's sent once, with its
  key.

With abilities on (the default), `make:resource --backend` generates a list
and a detail view that hide New, Edit and Delete when `$can("<plural>.create")`
and the others say no, preferring a record's `can.update` / `can.delete`
when the API sends it. rata prints the permissions to create and
`Route::elyraAbilities()`.

### A file field

```bash
rata make:resource Customer --backend /api/customers --generate name:string 'contract:file?'
```

A `file` field is a file on the server ([files](#files)):

- The record has its name (`contract: Option<String>`), what the API answers.
- `store` and `update` take `contract: Option<ChosenFile>` beside the input.
  With a file, the input goes as a form with the file beside it (multipart);
  without, as JSON, as before. An update with a file is sent as a `POST` with
  `_method=PUT`. Offline, it waits in the outbox with a copy.
- `customers_contract(id, to)` downloads it to where the user chose in a save
  dialog.
- The form has `@elyra/ui`'s [`FileField`](ui/file-field.md) in a `Field`:
  a button that opens the file dialog, and the first one takes a file
  dropped on the window. Laravel's message for the file shows under it. The
  detail view's file name downloads it. (Before 0.23, rata wrote an
  `app/src/resources/FileField.svelte`; a form generated then keeps using
  it.)
- rata prints the controller's lines (`$request->file('contract')->store(..)`,
  keeping the name and where it's stored) and the download route
  (`Storage::download(..)`).

The app needs elyra's `system` feature for the dialogs; rata says so.

rata prints what the Laravel side needs: `Route::apiResource`, the
`BroadcastsEvents` model and channel rule above, and the idempotency
middleware. The `CustomerController` in
`scripts/laravel-backend.sh` shows an `index` that reads that query. For now the project needs the `database` feature too,
because the resource registry also lists migrations.

## The two halves, checked

The desktop app's types and the Laravel API drift apart without anyone
noticing until a user's list fails to decode. `php artisan elyra:contract`
describes the API (routes, `FormRequest` rules, abilities, and each read's
answer sampled as a user), and `rata check --backend` compares the app with
it ([RFC 0040](proposals/0040-the-two-halves-agree.md)): a route a command
calls that isn't there, a field its type needs that isn't sent or comes as
`null`, an input field the rules require. See
[the CLI](cli.md#against-the-laravel-api).

## Testing

```rust
use elyra::auth::MemoryTokens;
use elyra::http::{Http, HttpFake, Method};

let fake = HttpFake::new()
    .get("https://crm.test/api/customers", 200, json!({ "data": [], "total": 0, "per_page": 25, "current_page": 1, "last_page": 1 }))
    .post("https://crm.test/api/customers", 422, json!({ "errors": { "email": ["Taken."] } }));
let app = TestApp::new(
    App::new()
        .backend(Backend::new("https://crm.test"))
        .token_store(Arc::new(MemoryTokens::new().with("backend-token:https://crm.test", "1|token")))  // signed in
        .commands(commands())
        .swap(Http::fake(fake.clone())),
);
let errors = app.invoke_validation_errors("customers_store", (input,)).await.unwrap();
fake.assert_sent("POST", "https://crm.test/api/customers");
```

`TestApp` keeps tokens in memory unless told otherwise, so a test never
touches the keychain. `MemoryTokens::failing()` behaves like a system without
one. `Secrets` is a token store too: `.token_store(Arc::new(secrets.clone()))`
with `Secrets::fake()` keeps each server's token where a test can read it.
One `HttpFake` answers any number of servers, by their full URLs, so two
servers signed in at once are tested as one
(`framework/tests/multiple_servers.rs`).

`PusherFake` stands in for Reverb or Askr. Point the backend at it with
`.broadcasting(pusher.config())`, then broadcast:

```rust
let pusher = PusherFake::start().await;
// …an app with `.broadcasting(pusher.config()).follow("customers", "/api/customers")`, signed in…
pusher.wait_for_subscriptions(1).await;
pusher.broadcast("private-customers", "CustomerCreated", json!({ "model": { "id": 4 } }));
list.next().await;   // re-ran
```

Offline, the backend needs a database for its copy and its outbox. A route
marked `unreachable` is a network that's gone, and a later route for the same
URL brings it back:

```rust
let fake = HttpFake::new()
    .post("https://crm.test/api/sanctum/token", 200, json!("1|token"))
    .get("https://crm.test/api/user", 200, json!({ "id": 1 }))
    .unreachable(Method::Post, "https://crm.test/api/customers")
    .unreachable(Method::Get, "https://crm.test/up");
// …an app with `.bind(db)`, `.backend(Backend::new("https://crm.test").offline())`
// and `.swap(Http::fake(fake.clone()))`, signed in with `Auth::sign_in`…
assert_eq!(app.invoke_err_kind("customers_store", (input,)).await.as_deref(), Some("queued"));

fake.clone().post("https://crm.test/api/customers", 201, json!({ "data": { "id": 7 } }));
app.get::<Outbox>().flush().await;
assert!(app.get::<Outbox>().items().await.is_empty());   // sent
```

`make:resource --backend` generates this test for each resource.

A notification is a broadcast on the user's channel. `Notifier::fake()`
stands in for the OS's notification center:

```rust
// …an app with `.broadcasting(pusher.config()).notifications()`, signed in as user 1,
// and `.swap(Notifier::fake()).swap(Store::fake())`…
pusher.broadcast(
    "private-App.Models.User.1",
    "Illuminate\\Notifications\\Events\\BroadcastNotificationCreated",
    json!({ "id": "9b1", "type": "invoice-paid", "title": "Invoice paid", "url": "/invoices/7" }),
);
app.get::<Notifier>().assert_shown(|n| n.title == "Invoice paid");
app.get::<Notifier>().click(0);   // as the user would
```

[`scripts/laravel-backend.sh`](../scripts/laravel-backend.sh) builds an app with
all of it. CI runs Elyra against it offline too, through a proxy the test
pulls the plug on.

Against a real Laravel app:

```bash
scripts/laravel-backend.sh /tmp/api
# Reverb too: the customers broadcast their changes, so writes need it
(cd /tmp/api && php artisan serve --port 8765 & php artisan reverb:start --port 8080 &)
ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend --test laravel_backend

# Broadcasting, through Reverb (or Askr's --pusher) with the app's key
ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= /tmp/api/.env | cut -d= -f2)@127.0.0.1:8080" \
  cargo test -p elyra --features backend,database --test laravel_broadcasting

# Working offline: a proxy the test pulls the plug on
ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend,database --test laravel_offline

# Notifications, through Reverb
ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="…@127.0.0.1:8080" \
  cargo test -p elyra --features backend --test laravel_notifications
```

CI runs all four, broadcasting through Reverb and then through Askr.

## Related

- [HTTP client](http.md) · [Live queries](live-queries.md) · [Events](events.md) ·
  [Resources](resources.md) · [Secrets](secrets.md) · [Security](security.md)
