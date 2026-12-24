---
name: elyra-desktop-backend
description: Keep this Laravel app working as the backend of an Elyra Framework desktop app — the Sanctum token routes, tokens issued another way (SSO, a token per workspace), the user route the desktop reads, 422 validation JSON, status codes the desktop maps to error kinds, idempotent writes from the offline outbox (Idempotency-Key), If-Unmodified-Since conflicts, broadcasting for live lists, database + broadcast notifications, file uploads and downloads, and the user's abilities. Use when adding or changing API routes, controllers, API resources, validation, broadcasting or notifications that the desktop app uses.
---

# The Laravel side of an Elyra desktop app

The desktop app (Rust + Svelte, Elyra Framework) is a client of this API.
Its `Backend` signs in with a Sanctum token kept in the OS keychain and asks
for JSON on every request.

## Routes

```php
// routes/api.php
use Elyra\Backend\Http\Middleware\Idempotent;

Route::elyraAuth();   // POST /sanctum/token, and with auth:sanctum: DELETE /sanctum/token, GET /user

Route::middleware(['auth:sanctum', Idempotent::class])->group(function () {
    Route::elyraNotifications();   // GET /notifications, POST /notifications/read-all, POST /notifications/{id}/read
    Route::apiResource('customers', CustomerController::class);
});
```

- `php artisan install:api` installs Sanctum; the user model needs
  `HasApiTokens`.
- The token route takes `email`, `password` and `device_name` (the desktop
  sends `<host> · <app>`) and answers the plain-text token. Bad credentials
  are a `422` on `email`.

## Who the user is, and with which token

The desktop may also be handed a token another way (OAuth's device
authorization grant through the browser, for SSO and 2FA) and adopt it.
Then it reads the user from its own route, and revokes the token there:

```php
// routes/api.php, inside auth:sanctum: what the desktop's user_route reads
Route::get('/v1/me', function (Request $request) {
    $token = $request->user()->currentAccessToken();

    return [
        'user' => $request->user()->only('id', 'name', 'email', 'avatar_url'),
        // With a token per workspace: the one this token names (the app's own lookup).
        'workspace' => Workspace::forToken($token)?->only('id', 'name'),
    ];
});

// what its revoke_route DELETEs: this token only
Route::delete('/v1/me/token', function (Request $request) {
    $request->user()->currentAccessToken()->delete();

    return response()->noContent();
});
```

- **Keep the user value's shape.** The desktop finds the user's id at a
  path it was built with (`user_id_path("user.id")`, `id` by default) and,
  with workspaces, the workspace's id (`workspace.id`). The id names the
  user's channel, the user among presence members and whose offline copy
  is whose; moving it breaks those. Add fields; don't move them.
- **A token per workspace:** when a token names one workspace, the desktop
  keeps one per workspace and switches between them without signing out.
  A `401` on a token ends that workspace only, so answer `401` for a
  token that's revoked or expired, and `403` for what the user may not do
  in a workspace that's still theirs.
- **Channels named from the user** (`private-user.{id}`,
  `private-workspace.{id}`) are ordinary private channels with a rule each
  in `routes/channels.php`; the desktop fills the id in from the user
  value.
- **Each company's own server:** the desktop may be signed in to several
  servers at once, each this same app. Each answers for itself; nothing
  is shared between them. Give each its own Reverb settings through
  `Route::elyraBroadcasting()` (below).

## Answers the desktop understands

| Laravel answers | The desktop shows |
| --- | --- |
| `422 { message, errors }` | the messages under each field of the form |
| `401`, `419` | signed out ("please sign in again") |
| `403 { message }` | denied, with the message |
| `404` | not found |
| `409`, `412` | a conflict (keep mine / take theirs) |
| `429` + `Retry-After` | try again later |
| `5xx` | a server error, without the page |

So: validate with Form Requests or `$request->validate()`, authorize with
policies (`403`), and never answer an error with `200`.

## Shapes

- Lists: `->elyraList($request, [...])` on the query (this package, RFC 0071):
  the desktop's list sends `search`, `filters[...]`, `sort`, `direction`,
  `page`, `per_page` and `group`, and `elyraList` takes what its options
  allow:

  ```php
  return Invoice::query()->elyraList($request, [
      'search' => ['number', 'customer'],
      'sort' => ['number', 'due', 'amount'],
      'filters' => ['status' => 'options', 'amount' => 'range', 'due' => 'dates', 'customer' => 'text'],
      'totals' => ['amount' => 'sum'],
      'groups' => ['customer', 'status'],
  ]);
  ```

  It answers Laravel's paginator with `totals` beside `data`, and for a
  `group` from `groups`, the page ordered by it first and `groups` with
  each group's count and totals (RFC 0074). A plain
  `->paginate()` or an API Resource collection (`{ data, links, meta }`)
  still reads, without filters or totals.
- Saved views (RFC 0076): `Route::elyraViews()` inside `auth:sanctum`, and
  `\Elyra\Backend\ElyraBackend::views()` in a provider's `boot` (the
  `elyra_views` table). A user's own views of a list, on every machine, and
  the shared ones; sharing needs the ability `elyra.views.share`. The
  desktop turns it on with `Backend::new(url).views()`.
- A record's history (RFC 0089): `use \Elyra\Backend\Concerns\ElyraHistory;`
  on the model (`$historyHidden` for fields left out besides `$hidden`),
  `\Elyra\Backend\ElyraBackend::history()` in a provider's `boot` (the
  `elyra_history` table), and `Route::elyraHistory(['invoices' =>
  Invoice::class])` inside `auth:sanctum`: `GET /invoices/{id}/history`,
  after the `view` policy. Each create, update, delete and restore is a
  line by the signed-in user; `elyraUpdateMany`, `elyraDestroyMany` and
  `elyraRestoreMany` put their rows' lines under one batch.
  `php artisan elyra:history:prune --days=365` for an app that mustn't
  keep it forever. Don't write an observer that logs changes. The same
  `elyraHistory()` answers putting a value back (RFC 0091), a line's and
  a batch's, through the `update` policy.
- The app's activity (RFC 0090): `Route::elyraActivity(['invoices' =>
  Invoice::class, ...])` inside `auth:sanctum`, each model only for a
  user its policy's `viewAny` lets list them; `$historyTitle` names the
  record in a line (default `name`, `title` or `number`).
- Comments (RFC 0092): `use \Elyra\Backend\Concerns\ElyraComments;` on
  the model, `\Elyra\Backend\ElyraBackend::comments()` in a provider's
  `boot`, `Route::elyraComments(['invoices' => Invoice::class])` inside
  `auth:sanctum`, and the record's channel `invoices.{id}` in
  routes/channels.php. A mention notifies (`CommentMentioned`); each
  comment is broadcast as `ElyraComment` on that channel. Its author, or
  a user who `can('comments.moderate')`, changes it. Don't write a
  `notes` table and controller.
- One record: the model, or an API Resource (`{ data: … }`).
- Timestamps as Laravel serializes them (ISO 8601).

## Writes saved offline

The desktop queues writes while offline and sends each once, oldest first,
with the `Idempotency-Key` it was first tried with. `Idempotent` (after
`auth:sanctum`) answers a repeated key from its record for 24 hours, so a
write that reached the server before the connection dropped isn't made
twice. A refused write sent again carries a new key.

A write may carry `If-Unmodified-Since` (the record's `updated_at`):

```php
abort_if($request->hasHeader('If-Unmodified-Since')
    && $customer->updated_at->gt(Carbon::parse($request->header('If-Unmodified-Since'))), 412,
    'Someone changed this customer meanwhile.');
```

## Live lists: broadcasting

```php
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

// bootstrap/app.php: channel auth under /api, with the Sanctum token
->withBroadcasting(__DIR__.'/../routes/channels.php', [
    'prefix' => 'api', 'middleware' => ['api', 'auth:sanctum'],
])

// routes/api.php, inside auth:sanctum: where the desktop connects, for an
// app that reads it from the server (Backend::broadcasting_from)
Route::elyraBroadcasting();   // GET /desktop/broadcasting: { key, host, port, scheme }
```

Reverb or Askr (`askr serve --pusher`) carries it. The desktop sends
`X-Socket-ID`, so `->toOthers()` skips the app whose own write it was. Events
are queued: run a worker or `QUEUE_CONNECTION=sync`.

Who else has a record open: a presence channel, which the desktop app joins
as Echo does (`Echo.join('customers.42')`). What the rule returns is what
every member sees: keep it to an id, a name and an avatar URL.

```php
// routes/channels.php
Broadcast::channel('customers.{id}', fn ($user, $id) =>
    $user->can('view', Customer::find($id))
        ? ['id' => $user->id, 'name' => $user->name, 'avatar' => $user->avatar_url]
        : false);
```

Who's editing it: the desktop app whispers `editing` on the same channel, as
Echo does, so the web half says it and hears it with Echo alone. It's
information, not a lock; the save still checks. Reverb's default
(`REVERB_APP_ACCEPT_CLIENT_EVENTS_FROM=members`) names the sender.

```js
const channel = Echo.join(`customers.${id}`);
channel.whisper("editing", { editing: true });   // and false when done
channel.listenForWhisper("editing", (e, { user_id }) => show(user_id, e.editing));
```

A channel per record that a window listens to while it shows it (an agent's
run, `private-task.{id}`): an ordinary private channel and rule. The desktop
app lists it with `Backend::listen(["task.*"])` and authorizes it at the same
broadcasting auth route, as `Echo.private('task.01JD…')` does.

```php
// routes/channels.php
Broadcast::channel('task.{task}', fn ($user, Task $task) =>
    $user->workspaces->contains($task->workspace_id));
```

## What a user may do

```php
// routes/api.php, inside auth:sanctum
Route::elyraAbilities();   // GET /abilities: ["customers.view", "customers.delete", …]
```

- With spatie/laravel-permission it answers the user's permissions (roles
  included); without it, each ability in `config('elyra.abilities')` the Gate
  allows (`vendor:publish --tag=elyra-config`).
- The desktop hides and refuses what the list doesn't allow, and the server
  still decides: keep `->authorize(..)` / `abort_unless(..can(..), 403)`.
  Name abilities `resource.verb`, as `rata make:resource` does.
- Per record, add `can` to the API Resource (`'update' => $request->user()->can('update', $this->resource)`).

## The desktop's assistant

```php
// routes/api.php, inside auth:sanctum
Route::elyraAssistant();   // POST /elyra/assistant/v1/messages
```

- Set `ANTHROPIC_API_KEY` in `.env`; it never leaves the server.
- `config('elyra.assistant')` caps what may be asked: `models`,
  `max_tokens`, `per_minute` per user, `server_tools` (off).
- A streamed request (`stream: true`) is passed through as Claude writes
  it, so the desktop shows the answer word by word. Behind nginx it sends
  `X-Accel-Buffering: no`; a server that buffers anyway sets
  `ELYRA_ASSISTANT_STREAM=false`, and the desktop asks for answers whole.
- Listen to `Elyra\Backend\Events\AssistantUsed` to record each user's
  tokens. `$inputTokens` is the whole prompt; `$cacheReadTokens` and
  `$cacheWriteTokens` are the parts of it Claude's prompt cache read back
  and kept, priced apart.
- **Code mode** (the desktop's `Assistant::code_mode()`) is refused with a
  `422` unless `ELYRA_ASSISTANT_CODE_EXECUTION=true`
  (`config('elyra.assistant.code_execution')`). It's the server owner's
  call: the results of the tool calls Claude's code makes go to
  Anthropic's code execution sandbox, are kept up to 30 days, and aren't
  covered by zero data retention. Other server tools stay off
  (`server_tools`).
- The assistant calls the desktop's commands, which call this API as the
  user: policies and `abort_unless(..can(..))` still decide.
- With `permission.events_enabled`, the package broadcasts
  `AbilitiesChanged` on the user's channel when spatie's roles or
  permissions change; dispatch it yourself for other changes.

## The desktop's speech to text

```php
// routes/api.php, inside auth:sanctum
Route::elyraTranscription();   // POST /elyra/transcription/v1/audio/transcriptions
```

- Set `OPENAI_API_KEY` in `.env`; it never leaves the server.
- `config('elyra.transcription')` caps what may be sent: `models`,
  `max_kb` (25 MB, OpenAI's limit) and `per_minute` per user.
- The request is OpenAI's own (multipart `file`, `model`, `language`) and
  the answer is OpenAI's `{ "text": … }`, passed back as it came.
- Listen to `Elyra\Backend\Events\TranscriptionUsed` to record each user's
  use. It carries the model and the file's size, never the audio or text.

## The desktop's updates

```php
Route::elyraUpdates();   // inside auth:sanctum: GET /desktop/update, GET /desktop/download/{file}
```

```bash
php artisan elyra:release Felagi-1.5.0-macos-aarch64.zip 1.5.0 macos-aarch64 --notes-file=CHANGES.md
```

- The desktop asks with `platform` (`macos-aarch64`, `windows-x86_64`, …)
  and its `version`; the answer is the newest newer release, or `204`.
- The file is downloaded through the route with the user's token, so keep
  `config('elyra.updates.disk')` private. The answer's `url` is a path: the
  desktop downloads only from the server it asked.
- On macOS the file is a zip of the signed `.app`
  (`ditto -c -k --keepParent App.app App.zip`).

## Files

The desktop uploads a file as `multipart/form-data`, the form's fields
beside it; a `PUT`/`PATCH` with a file arrives as a `POST` with
`_method=PUT`, which Laravel routes as `update`. An upload saved offline
arrives later with its `Idempotency-Key`, like any write.

```php
$request->validate(['contract' => ['nullable', 'file', 'mimes:pdf', 'max:20480']]);
if ($request->hasFile('contract')) {
    $customer->contract_path = $request->file('contract')->store('contracts');
    $customer->contract = $request->file('contract')->getClientOriginalName();
}

// routes/api.php
Route::get('/customers/{customer}/contract', fn (Customer $customer) =>
    Storage::download($customer->contract_path, $customer->contract));
```

- Refuse a file with validation rules: the `422` shows on its field. A body
  over `post_max_size` (or nginx's `client_max_body_size`) is a `413`, which
  the desktop shows on the field too; raise those limits for large files.
- Downloads: give the name (`Storage::download`'s second argument, or a
  `Content-Disposition`), which the desktop uses, cleaned. A signed URL
  (`Storage::temporaryUrl`) is fetched without the token.
- Keep the stored path out of the API (`$hidden`); answer the file's name.

## Notifications

```php
public function via(object $notifiable): array
{
    return ['database', 'broadcast'];
}

public function toArray(object $notifiable): array
{
    return ['title' => 'Invoice paid', 'body' => 'Invoice 7 was paid.', 'url' => '/invoices/7'];
}
```

The `notifications` table (`php artisan make:notifications-table`) and
`Route::elyraNotifications()`. The desktop hears them on the user's private
channel `App.Models.User.{id}`; reading them anywhere broadcasts
`NotificationsRead` to the user's other devices. `url` should be a path in
the desktop app (`/invoices/7`).

## When the API changes

The desktop project mirrors responses in Rust types. After changing a field,
route or resource shape here, change those types there and run
`rata codegen`; its `HttpFake` tests show what it expects. Add fields rather
than renaming or removing them, and keep old routes until the desktop app is
updated.

## Upgrading the package

`elyracode/elyra-backend` and the desktop project are developed at the same
Elyra release: `rata upgrade` in the desktop project moves both when its
`elyra.toml` has `[check] backend` with this app's folder. By hand, update
the package to the release the desktop project is on. **Deploy the server
before the desktop app is released**: installed desktops update later, each
in its own time, so the server has to answer both. Its migrations are
published by tag (`elyra-views`, `elyra-comments`, …): when a release's notes name a new
one, run `php artisan vendor:publish --tag=<tag>`, then
`php artisan migrate`. A published `config/elyra.php` keeps its old
values: compare it with the package's (the assistant's `models`, say, where
a model the desktop asks for must be listed).
