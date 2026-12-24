#!/usr/bin/env bash
# A real Laravel API for RFC 0005's, 0006's and 0007's end-to-end tests: a
# fresh Laravel app with Sanctum, the three routes docs/backend.md asks for, a
# `customers` apiResource (validated, and listed through the package's
# `elyraList`: searched, filtered, sorted, paged and totalled) that broadcasts
# its changes on `private-customers` (Reverb installed; point it at Askr's
# `--pusher` instead with REVERB_HOST/PORT), answers a repeated
# Idempotency-Key from its record and refuses a stale update with a 412,
# notifies the user of each customer created (RFC 0008: the `database` and
# `broadcast` channels, the routes `rata make:notifications` prints), takes a
# customer's contract as an upload and hands it back as a download (RFC 0009,
# what `make:resource --backend` prints for a `file` field), and a user to
# sign in as — ada@example.com / secret, who may do everything with customers,
# and bob@example.com / secret, who may only see them (RFC 0010: spatie's
# permissions, read through this repository's elyracode/elyra-backend), and
# a presence channel for each customer, `presence-customers.{id}`, that lets
# in whoever may view it (RFC 0015).
#
#   scripts/laravel-backend.sh <dir>          # build it
#   (cd <dir> && php artisan serve --port 8765 & php artisan reverb:start --port 8080 &)
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend --test laravel_backend
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend --test laravel_lists
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= <dir>/.env | cut -d= -f2)@127.0.0.1:8080" \
#     cargo test -p elyra --all-features --test laravel_broadcasting
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend,database --test laravel_offline
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= <dir>/.env | cut -d= -f2)@127.0.0.1:8080" \
#     cargo test -p elyra --features backend --test laravel_notifications
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 cargo test -p elyra --features backend,database --test laravel_files
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= <dir>/.env | cut -d= -f2)@127.0.0.1:8080" \
#     cargo test -p elyra --features backend,database --test laravel_abilities
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_ASSISTANT_UPSTREAM=127.0.0.1:8766 \
#     cargo test -p elyra --features ai,backend --test laravel_assistant
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_TRANSCRIPTION_UPSTREAM=127.0.0.1:8767 \
#     cargo test -p elyra --features ai,backend,microphone --test laravel_transcription
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= <dir>/.env | cut -d= -f2)@127.0.0.1:8080" \
#     cargo test -p elyra --features backend --test laravel_presence
#   ELYRA_LARAVEL_URL=http://127.0.0.1:8765 ELYRA_PUSHER="$(grep ^REVERB_APP_KEY= <dir>/.env | cut -d= -f2)@127.0.0.1:8080" \
#     cargo test -p elyra --features backend,database,updater --test laravel_desktop_routes
#
# Needs PHP 8.3+ and Composer. Runs locally too.
set -euo pipefail

dir="${1:?usage: scripts/laravel-backend.sh <dir>}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
composer create-project laravel/laravel "$dir" --prefer-dist --no-interaction --quiet
cd "$dir"
php artisan install:api --without-migration-prompt --no-interaction >/dev/null

# The user model issues tokens.
python3 - <<'PY'
import pathlib
p = pathlib.Path("app/Models/User.php")
s = p.read_text()
s = s.replace("use Illuminate\\Notifications\\Notifiable;",
              "use Illuminate\\Notifications\\Notifiable;\nuse Laravel\\Sanctum\\HasApiTokens;", 1)
s = s.replace("use HasFactory, Notifiable;", "use HasApiTokens, HasFactory, Notifiable;", 1)
assert "HasApiTokens, HasFactory" in s, "the User model changed shape"
p.write_text(s)
PY

# RFC 0010: spatie/laravel-permission, and this repository's
# elyracode/elyra-backend for Route::elyraAbilities() and AbilitiesChanged.
composer config repositories.elyra "{\"type\": \"path\", \"url\": \"$repo/laravel\", \"options\": {\"symlink\": false}}"
composer require "elyracode/elyra-backend:@dev" spatie/laravel-permission --no-interaction --quiet
php artisan vendor:publish --provider="Spatie\Permission\PermissionServiceProvider" --quiet
python3 - <<'PY'
import pathlib, re
p = pathlib.Path("app/Models/User.php")
s = p.read_text()
s = s.replace("use Laravel\\Sanctum\\HasApiTokens;", "use Laravel\\Sanctum\\HasApiTokens;\nuse Spatie\\Permission\\Traits\\HasRoles;", 1)
s = s.replace("use HasApiTokens, HasFactory, Notifiable;", "use HasApiTokens, HasFactory, HasRoles, Notifiable;", 1)
assert "HasRoles, Notifiable" in s, "the User model changed shape"
p.write_text(s)
# spatie tells when a permission is given or taken: the desktop hears it.
p = pathlib.Path("config/permission.php")
s = p.read_text()
s, n = re.subn(r"'events_enabled'\s*=>\s*false", "'events_enabled' => true", s)
assert n == 1, "config/permission.php has no events_enabled"
p.write_text(s)
PY


# The routes from docs/backend.md, and a resource.
cat >routes/api.php <<'PHP'
<?php

use App\Http\Controllers\CustomerController;
use App\Http\Controllers\NotificationController;
use App\Http\Controllers\NoteController;
use App\Http\Middleware\Idempotent;
use App\Models\User;
use Elyra\Backend\Events\AssistantUsed;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Facades\Route;
use Illuminate\Validation\ValidationException;

Route::post('/sanctum/token', function (Request $request) {
    $request->validate([
        'email' => 'required|email',
        'password' => 'required',
        'device_name' => 'required',
    ]);
    $user = User::where('email', $request->email)->first();
    if (! $user || ! Hash::check($request->password, $user->password)) {
        throw ValidationException::withMessages([
            'email' => ['The provided credentials are incorrect.'],
        ]);
    }
    return $user->createToken($request->device_name)->plainTextToken;
});

// Idempotent after auth:sanctum, so it knows whose key it is (RFC 0007).
Route::middleware(['auth:sanctum', Idempotent::class])->group(function () {
    Route::delete('/sanctum/token', fn (Request $request) => $request->user()->currentAccessToken()->delete());
    Route::get('/user', fn (Request $request) => $request->user());
    // RFC 0086: a set of many customers, before the resource's own PATCH.
    Route::patch('customers', [CustomerController::class, 'updateMany']);
    // RFC 0087: many customers deleted.
    Route::delete('customers', [CustomerController::class, 'destroyMany']);
    // RFC 0088: the deleted customers restored.
    Route::post('customers/restore', [CustomerController::class, 'restoreMany']);
    Route::apiResource('customers', CustomerController::class);
    // RFC 0089: a customer's history, through its `view` policy.
    Route::elyraHistory(['customers' => \App\Models\Customer::class]);
    // RFC 0090: every customer's history in one place, through `viewAny`.
    Route::elyraActivity(['customers' => \App\Models\Customer::class]);
    // RFC 0092: a customer's comments, through its `view` policy.
    Route::elyraComments(['customers' => \App\Models\Customer::class]);
    // RFC 0097: a customer sent to someone to approve.
    Route::elyraApprovals(['customers' => \App\Models\Customer::class]);
    // RFC 0095: a user's reminders on a customer, through its `view` policy.
    Route::elyraReminders(['customers' => \App\Models\Customer::class]);
    // RFC 0094: who watches a customer, through its `view` policy.
    Route::elyraWatchers(['customers' => \App\Models\Customer::class]);
    // RFC 0096: who a customer may be assigned to.
    Route::elyraPeople();
    // RFC 0102: the teams, and a customer taken from its queue.
    Route::elyraTeams(['customers' => \App\Models\Customer::class]);
    Route::elyraStages(['customers' => \App\Models\Customer::class]);
    // RFC 0105: away, and who decides in the user's place.
    Route::elyraAway();
    // RFC 0099: the user's inbox, across the customers.
    Route::elyraInbox(['customers' => \App\Models\Customer::class]);
    // RFC 0010: what the signed-in user may do, from the package.
    Route::elyraAbilities();
    // RFC 0076: a list's saved views, the user's and the team's.
    Route::elyraViews();
    // RFC 0011: the desktop's assistant reaches Claude through here.
    Route::elyraAssistant();
    // What AssistantUsed told last, for the test to read back.
    Event::listen(fn (AssistantUsed $e) => Cache::put('assistant-used', [
        $e->inputTokens, $e->outputTokens, $e->cacheReadTokens, $e->cacheWriteTokens,
    ]));
    Route::get('/assistant-used', fn () => Cache::get('assistant-used'));
    // RFC 0032: the desktop's recordings become text through here.
    Route::elyraTranscription();
    // RFC 0021: the Reverb settings the desktop connects with.
    Route::elyraBroadcasting();
    // RFC 0024: the desktop's updates, from this server.
    Route::elyraUpdates();
    // For the tests: give a user a permission, or take it, as an admin
    // would on the web.
    Route::post('/test/permissions', function (Request $request) {
        $user = User::where('email', $request->input('email'))->firstOrFail();
        $request->boolean('revoke')
            ? $user->revokePermissionTo($request->input('permission'))
            : $user->givePermissionTo($request->input('permission'));
        return $user->getAllPermissions()->pluck('name');
    });
    // For the tests: what the schedule runs every minute (RFC 0095).
    Route::post('/test/reminders/send', fn () => ['told' => \Elyra\Backend\Reminders\Reminders::tellDue(time())]);
    // RFC 0009: a customer's contract, downloaded; with the version it is
    // (RFC 0038), so a save from the desktop is checked against it.
    Route::get('/customers/{customer}/contract', fn (\App\Models\Customer $customer) =>
        \Illuminate\Support\Facades\Storage::download($customer->contract_path, $customer->contract)
            ->setLastModified($customer->updated_at));
    // RFC 0038: the contract saved back from the app it was edited in, unless
    // someone changed the customer since that version.
    Route::put('/customers/{customer}/contract', function (Request $request, \App\Models\Customer $customer) {
        abort_if($customer->changedSince($request), 412, 'Someone changed this customer meanwhile.');
        $request->validate(['file' => ['required', 'file', 'max:20480']]);
        $customer->contract_path = $request->file('file')->store('contracts');
        $customer->contract = $request->file('file')->getClientOriginalName();
        $customer->touch();
        return response()->json($customer)->setLastModified($customer->updated_at);
    });
    // RFC 0040: a FormRequest whose rules ask for the user, as
    // `elyra:contract --as` reads them.
    Route::post('/customers/{customer}/notes', [NoteController::class, 'store']);
    // Laravel's notifications (RFC 0008), as `rata make:notifications` prints them.
    Route::get('/notifications', [NotificationController::class, 'index']);
    Route::post('/notifications/read-all', [NotificationController::class, 'readAll']);
    Route::post('/notifications/{id}/read', [NotificationController::class, 'read']);
});
PHP

# Working offline (RFC 0007): a write sent again with its Idempotency-Key is
# answered from the record — the middleware docs/backend.md gives.
mkdir -p app/Http/Middleware
cat >app/Http/Middleware/Idempotent.php <<'PHP'
<?php

namespace App\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;

class Idempotent
{
    /** A write that happened, answered again for 24 h per key and user. */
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
}
PHP

php artisan make:model Customer --migration --quiet
migration=$(ls database/migrations/*_create_customers_table.php)
python3 - "$migration" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
s = p.read_text()
s = s.replace("$table->id();", "$table->id();\n            $table->string('name');\n            $table->string('email')->unique();\n            $table->string('contract')->nullable();\n            $table->string('contract_path')->nullable();\n            $table->integer('credit')->default(0);\n            $table->string('since')->nullable();\n            $table->string('handler_id')->nullable();\n            $table->string('queue_id')->nullable();\n            $table->string('due_on')->nullable();\n            $table->string('stage')->nullable();\n            $table->softDeletes();", 1)
p.write_text(s)
PY
cat >app/Models/Customer.php <<'PHP'
<?php

namespace App\Models;

use Illuminate\Broadcasting\PrivateChannel;
use Illuminate\Database\Eloquent\BroadcastsEvents;
use Illuminate\Database\Eloquent\Model;

class Customer extends Model
{
    use BroadcastsEvents;
    use \Elyra\Backend\Concerns\ChecksUnmodifiedSince;
    // RFC 0088: a deleted customer is kept, in the trash.
    use \Illuminate\Database\Eloquent\SoftDeletes;
    // RFC 0089: who changed what, and when.
    use \Elyra\Backend\Concerns\ElyraHistory;
    // RFC 0092: the conversation beside it.
    use \Elyra\Backend\Concerns\ElyraComments;
    // RFC 0097: approved by someone else; a change to its credit asks again.
    // RFC 0101: over 10 000 of credit, Cy (finance) approves it too, after.
    public function approvalSteps(): array
    {
        // RFC 0102: over 100 000, the Finance team instead, any one of it.
        if ($this->credit > 100000) {
            return [\Elyra\Backend\Teams\Team::where('name', 'Finance')->first()];
        }

        return $this->credit > 10000 ? [\App\Models\User::where('email', 'cy@example.com')->first()] : [];
    }

    use \Elyra\Backend\Concerns\ElyraApprovals;
    protected $approvalFields = ['credit'];
    // RFC 0095: a user's reminders on it.
    use \Elyra\Backend\Concerns\ElyraReminders;
    // RFC 0094: watched, and its watchers told.
    use \Elyra\Backend\Concerns\ElyraWatchers;

    protected $fillable = ['name', 'email', 'credit', 'since', 'handler_id', 'queue_id', 'due_on', 'stage'];
    // RFC 0096: who handles it, told when given it.
    use \Elyra\Backend\Concerns\ElyraAssignments;
    protected $assignees = ['handler_id'];
    // RFC 0102: a team's queue, taken by one of it.
    protected $teamFields = ['queue_id'];
    // RFC 0106: due by that day, its handler told before and when late.
    protected $dueField = 'due_on';

    // RFC 0107: where its work is, and the ways it moves on. Signed only
    // once approved; solved (done) only by who may close it.
    use \Elyra\Backend\Concerns\ElyraStages;

    protected function stages(): array
    {
        return [
            'new' => ['next' => ['open']],
            'open' => ['label' => 'In progress', 'next' => ['waiting', 'signed', 'solved']],
            // RFC 0110: three days waiting is too long; RFC 0111: at five, Ada is told.
            'waiting' => ['next' => ['open', 'solved'], 'stale' => '3 days', 'escalate' => '5 days'],
            'signed' => ['next' => ['solved'], 'approved' => true],
            'solved' => ['next' => ['open'], 'closed' => true, 'ability' => 'close'],
        ];
    }

    /**
     * RFC 0109: a day overdue, Ada (who leads) is told; an approval waiting,
     * Cy (finance). RFC 0111: stuck in a stage, Ada too.
     */
    public function escalateTo(string $why)
    {
        return \App\Models\User::where('email', $why === 'approval' ? 'cy@example.com' : 'ada@example.com')->first();
    }

    /** RFC 0099: a closed customer isn't work in the inbox. */
    public function scopeInbox($query)
    {
        return $query->where('name', 'not like', '%(closed)');
    }

    /** Where the contract is stored isn't the API's business. */
    protected $hidden = ['contract_path'];

    /** Nor its file's name in the history. */
    protected $historyHidden = ['contract'];

    /** Model broadcasting: every change, on `private-customers`. */
    public function broadcastOn(string $event): array
    {
        return [new PrivateChannel('customers')];
    }
}
PHP

cat >app/Http/Controllers/CustomerController.php <<'PHP'
<?php

namespace App\Http\Controllers;

use App\Models\Customer;
use Illuminate\Http\Request;
use Illuminate\Validation\Rule;

class CustomerController extends Controller
{
    /**
     * What `make:resource --backend` sends: search, filters, sort, direction,
     * per_page, group; answered by the package's `elyraList` (RFCs 0071, 0074;
     * `approval`, RFC 0098).
     */
    public function index(Request $request)
    {
        return Customer::query()->elyraList($request, [
            'search' => ['name', 'email'],
            'sort' => ['name', 'email', 'id', 'credit'],
            'filters' => ['name' => 'text', 'email' => 'text', 'credit' => 'range', 'since' => 'dates', 'id' => 'options', 'approval' => 'approval', 'due_on' => 'due', 'stage' => 'stage'],
            'totals' => ['credit' => 'sum'],
            'groups' => ['since', 'name'],
            'trashed' => true,
            // RFC 0108: the customers by their stages, as a board.
            'board' => 'stage',
        ]);
    }

    public function store(Request $request)
    {
        $customer = new Customer($request->validate([
            'name' => 'required|string|max:255',
            'email' => 'required|email|unique:customers',
            'credit' => 'sometimes|integer',
            'since' => 'sometimes|nullable|date_format:Y-m-d',
            'due_on' => 'sometimes|nullable|date_format:Y-m-d',
            'handler_id' => 'sometimes|nullable|exists:users,id',
            'queue_id' => 'sometimes|nullable|exists:elyra_teams,id',
            // RFC 0107: a new one starts as the first stage; another is refused.
            'stage' => 'sometimes|string|max:100',
        ]));
        $this->contract($request, $customer);
        $customer->save();
        // RFC 0008: the user hears of it on every device, the desktop too.
        $request->user()->notify(new \App\Notifications\CustomerCreated($customer));
        return $customer;
    }

    public function show(Customer $customer)
    {
        return $customer;
    }

    public function update(Request $request, Customer $customer)
    {
        // A write made offline (RFC 0007): only if nobody changed it since.
        if ($since = $request->header('If-Unmodified-Since')) {
            abort_if($customer->updated_at->gt(\Illuminate\Support\Carbon::parse($since)), 412,
                'Someone changed this customer meanwhile.');
        }
        $customer->fill($request->validate([
            'name' => 'sometimes|required|string|max:255',
            'email' => ['sometimes', 'required', 'email', Rule::unique('customers')->ignore($customer)],
            // RFC 0106: the date moved.
            'due_on' => 'sometimes|nullable|date_format:Y-m-d',
            // RFC 0107: a stage written here keeps the same rules as the move.
            'stage' => 'sometimes|string|max:100',
        ]));
        $this->contract($request, $customer);
        $customer->save();
        return $customer;
    }

    /**
     * RFC 0086: a column set for many customers (`PATCH /api/customers` with
     * `{ ids, values }`), answered by the package's `elyraUpdateMany`.
     */
    public function updateMany(Request $request)
    {
        return Customer::query()->elyraUpdateMany($request, [
            'rules' => [
                'name' => 'sometimes|required|string|max:255',
                'email' => ['sometimes', 'required', 'email', Rule::unique('customers')],
                'credit' => 'sometimes|integer',
                'since' => 'sometimes|nullable|date_format:Y-m-d',
                'due_on' => 'sometimes|nullable|date_format:Y-m-d',
                'handler_id' => 'sometimes|nullable|exists:users,id',
                'queue_id' => 'sometimes|nullable|exists:elyra_teams,id',
            ],
            'columns' => ['name', 'email', 'credit', 'since', 'handler_id', 'queue_id', 'due_on'],
        ]);
    }

    /** RFC 0088: deleted customers restored, answered by the package's `elyraRestoreMany`. */
    public function restoreMany(Request $request)
    {
        return Customer::query()->elyraRestoreMany($request);
    }

    /** RFC 0087: many customers deleted, answered by the package's `elyraDestroyMany`. */
    public function destroyMany(Request $request)
    {
        return Customer::query()->elyraDestroyMany($request);
    }

    /** RFC 0009: the contract arrives as an upload beside the fields. */
    private function contract(Request $request, Customer $customer): void
    {
        $request->validate(['contract' => ['nullable', 'file', 'mimes:pdf', 'max:20480']]);
        if ($request->hasFile('contract')) {
            $customer->contract_path = $request->file('contract')->store('contracts');
            $customer->contract = $request->file('contract')->getClientOriginalName();
        }
    }

    public function destroy(Request $request, Customer $customer)
    {
        // RFC 0010: the server decides, whatever the desktop shows.
        abort_unless($request->user()->can('customers.delete'), 403, 'You may not delete customers.');
        $customer->delete();
        return response()->noContent();
    }
}
PHP

# Laravel's notifications (RFC 0008): one for each customer created, kept for
# the list and broadcast on the user's channel; the list and its reads; and
# "read on the web", broadcast — what `rata make:notifications` prints.
mkdir -p app/Notifications app/Events
cat >app/Notifications/CustomerCreated.php <<'PHP'
<?php

namespace App\Notifications;

use App\Models\Customer;
use Illuminate\Notifications\Notification;

class CustomerCreated extends Notification
{
    public function __construct(public Customer $customer) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return [
            'title' => 'New customer',
            'body' => $this->customer->name,
            'url' => "/customers/{$this->customer->id}",
        ];
    }
}
PHP

cat >app/Events/NotificationsRead.php <<'PHP'
<?php

namespace App\Events;

use App\Models\User;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Broadcasting\PrivateChannel;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;

class NotificationsRead implements ShouldBroadcastNow
{
    use InteractsWithSockets;

    public function __construct(public User $user, public ?array $ids = null) {}

    public function broadcastOn(): array
    {
        return [new PrivateChannel('App.Models.User.'.$this->user->id)];
    }

    public function broadcastAs(): string
    {
        return 'NotificationsRead';
    }

    public function broadcastWith(): array
    {
        return ['ids' => $this->ids];
    }
}
PHP

mkdir -p app/Http/Requests
cat >app/Http/Requests/StoreNoteRequest.php <<'PHP'
<?php

namespace App\Http\Requests;

use Illuminate\Foundation\Http\FormRequest;
use Illuminate\Validation\Rule;

class StoreNoteRequest extends FormRequest
{
    public function authorize(): bool
    {
        return true;
    }

    /** Only the signed-in user may be named: the rules need $this->user(). */
    public function rules(): array
    {
        return [
            'body' => ['required', 'string', 'max:2000'],
            'for' => ['nullable', Rule::in([$this->user()->id])],
        ];
    }
}
PHP

cat >app/Http/Controllers/NoteController.php <<'PHP'
<?php

namespace App\Http\Controllers;

use App\Http\Requests\StoreNoteRequest;
use App\Models\Customer;

class NoteController extends Controller
{
    public function store(StoreNoteRequest $request, Customer $customer)
    {
        return response()->json(['customer' => $customer->id] + $request->validated(), 201);
    }
}
PHP

cat >app/Http/Controllers/NotificationController.php <<'PHP'
<?php

namespace App\Http\Controllers;

use App\Events\NotificationsRead;
use Illuminate\Http\Request;

class NotificationController extends Controller
{
    public function index(Request $request)
    {
        $user = $request->user();
        return $user->notifications()->paginate(20)->toArray()
            + ['unread' => $user->unreadNotifications()->count()];
    }

    public function read(Request $request, string $id)
    {
        $request->user()->notifications()->whereKey($id)->firstOrFail()->markAsRead();
        broadcast(new NotificationsRead($request->user(), [$id]))->toOthers();
        return response()->noContent();
    }

    public function readAll(Request $request)
    {
        $request->user()->unreadNotifications->markAsRead();
        broadcast(new NotificationsRead($request->user()))->toOthers();
        return response()->noContent();
    }
}
PHP
php artisan make:notifications-table --quiet

# RFC 0015: the policy the presence rule asks, from spatie's permissions.
mkdir -p app/Policies
cat >app/Policies/CustomerPolicy.php <<'PHP'
<?php

namespace App\Policies;

use App\Models\Customer;
use App\Models\User;

class CustomerPolicy
{
    /** RFC 0107: a customer is solved (closed) by who may delete customers. */
    public function close(User $user, Customer $customer): \Illuminate\Auth\Access\Response
    {
        return $user->can('customers.delete')
            ? \Illuminate\Auth\Access\Response::allow()
            : \Illuminate\Auth\Access\Response::deny('Only who may delete customers closes them.');
    }

    /** RFC 0102: one of its team takes it, who may only see customers otherwise. */
    public function take(User $user, Customer $customer): bool
    {
        return $user->can('customers.view');
    }

    public function view(User $user, Customer $customer): bool
    {
        // RFC 0099: a customer named "(hidden)" is one nobody may see, for the inbox's tests.
        return $user->can('customers.view') && ! str_ends_with((string) $customer->name, '(hidden)');
    }

    /** RFC 0090: the activity's customers, for a user who may list them. */
    public function viewAny(User $user): bool
    {
        return $user->can('customers.view');
    }

    /** RFC 0088: a restore asks each row; a user who may not delete may not restore. */
    public function restore(User $user, Customer $customer): \Illuminate\Auth\Access\Response
    {
        return $user->can('customers.delete')
            ? \Illuminate\Auth\Access\Response::allow()
            : \Illuminate\Auth\Access\Response::deny('You may not restore customers.');
    }

    /** RFC 0087: a delete of many asks each row, as the set does. */
    public function delete(User $user, Customer $customer): \Illuminate\Auth\Access\Response
    {
        if (! $user->can('customers.delete')) {
            return \Illuminate\Auth\Access\Response::deny('You may not delete customers.');
        }

        return str_starts_with($customer->name, 'Locked')
            ? \Illuminate\Auth\Access\Response::deny('This customer is locked.')
            : \Illuminate\Auth\Access\Response::allow();
    }

    /** RFC 0086: a set of many asks each row; a locked one says why not. */
    public function update(User $user, Customer $customer): \Illuminate\Auth\Access\Response
    {
        if (! $user->can('customers.update')) {
            return \Illuminate\Auth\Access\Response::deny('You may not change customers.');
        }

        return str_starts_with($customer->name, 'Locked')
            ? \Illuminate\Auth\Access\Response::deny('This customer is locked.')
            : \Illuminate\Auth\Access\Response::allow();
    }
}
PHP

# Broadcasting: Reverb, the channel auth route under `api` with Sanctum (as
# docs/backend.md says), who may hear `customers`, and events sent at once.
php artisan install:broadcasting --reverb --without-node --no-interaction >/dev/null
python3 - <<'PY'
import pathlib, re
p = pathlib.Path("bootstrap/app.php")
s = p.read_text()
s = s.replace("        channels: __DIR__.'/../routes/channels.php',\n", "", 1)
s = s.replace(
    "    ->withMiddleware(",
    "    ->withBroadcasting(\n"
    "        __DIR__.'/../routes/channels.php',\n"
    "        ['prefix' => 'api', 'middleware' => ['api', 'auth:sanctum']],\n"
    "    )\n"
    "    ->withMiddleware(",
    1,
)
assert "withBroadcasting" in s, "bootstrap/app.php changed shape"
p.write_text(s)
p = pathlib.Path("routes/channels.php")
p.write_text(p.read_text() + "\nBroadcast::channel('customers', fn ($user) => true);\n"
             # RFC 0015: who has a customer open, the rule docs/backend.md gives.
             "\nBroadcast::channel('customers.{id}', fn ($user, $id) =>\n"
             "    $user->can('view', App\\Models\\Customer::find($id))\n"
             "        ? ['id' => $user->id, 'name' => $user->name]\n"
             "        : false);\n")
p = pathlib.Path(".env")
p.write_text(re.sub(r"^QUEUE_CONNECTION=.*$", "QUEUE_CONNECTION=sync", p.read_text(), flags=re.M))
# RFC 0011: the server's key, and Anthropic is the test's stand-in on 8766.
p.write_text(p.read_text() + "\nANTHROPIC_API_KEY=sk-ant-server-test\n"
             "ELYRA_ASSISTANT_UPSTREAM=http://127.0.0.1:8766\n"
             "ELYRA_ASSISTANT_PER_MINUTE=10\n"
             # RFC 0027: the assistant's code mode, allowed on this server.
             "ELYRA_ASSISTANT_CODE_EXECUTION=true\n"
             # RFC 0032: the server's OpenAI key, and OpenAI is the test's
             # stand-in on 8767.
             "OPENAI_API_KEY=sk-openai-server-test\n"
             "ELYRA_TRANSCRIPTION_UPSTREAM=http://127.0.0.1:8767\n"
             "ELYRA_TRANSCRIPTION_PER_MINUTE=4\n"
             "ELYRA_TRANSCRIPTION_MAX_KB=64\n"
             # RFC 0109: an approval waiting three days is escalated.
             "ELYRA_APPROVALS_ESCALATE_AFTER=\"3 days\"\n")
PY

# RFC 0076: the saved views' table, and RFC 0089: the history's, turned on
# where an app turns them on.
python3 - <<'PY'
p = "app/Providers/AppServiceProvider.php"
s = open(p).read()
s = s.replace("public function boot(): void\n    {\n", "public function boot(): void\n    {\n        \\Elyra\\Backend\\ElyraBackend::views();\n        \\Elyra\\Backend\\ElyraBackend::history();\n        \\Elyra\\Backend\\ElyraBackend::comments();\n        \\Elyra\\Backend\\ElyraBackend::approvals();\n        \\Elyra\\Backend\\ElyraBackend::watchers();\n        \\Elyra\\Backend\\ElyraBackend::reminders();\n        \\Elyra\\Backend\\ElyraBackend::teams();\n        \\Elyra\\Backend\\ElyraBackend::away();\n        \\Elyra\\Backend\\ElyraBackend::due(['customers' => \\App\\Models\\Customer::class]);\n        // RFC 0110: each move between stages kept, for the times in stage.\n        \\Elyra\\Backend\\ElyraBackend::stages();\n        // RFC 0105: who may delete customers sets a colleague away.\n        \\Illuminate\\Support\\Facades\\Gate::define('elyra.away-for', fn ($user, $person) => $user->can('customers.delete'));\n", 1)
open(p, "w").write(s)
PY
grep -q 'ElyraBackend::views' app/Providers/AppServiceProvider.php || { echo "laravel-backend: views not turned on"; exit 1; }
grep -q 'ElyraBackend::history' app/Providers/AppServiceProvider.php || { echo "laravel-backend: history not turned on"; exit 1; }
grep -q 'ElyraBackend::comments' app/Providers/AppServiceProvider.php || { echo "laravel-backend: comments not turned on"; exit 1; }
grep -q 'ElyraBackend::approvals' app/Providers/AppServiceProvider.php || { echo "laravel-backend: approvals not turned on"; exit 1; }
grep -q 'ElyraBackend::reminders' app/Providers/AppServiceProvider.php || { echo "laravel-backend: reminders not turned on"; exit 1; }
grep -q 'ElyraBackend::watchers' app/Providers/AppServiceProvider.php || { echo "laravel-backend: watchers not turned on"; exit 1; }

php artisan migrate --force --quiet
# Seeded before Reverb runs: nobody to tell yet.
BROADCAST_CONNECTION=null php artisan tinker --execute='
foreach (["customers.view", "customers.create", "customers.update", "customers.delete", "customers.export", "elyra.views.share"] as $name) {
    Spatie\Permission\Models\Permission::create(["name" => $name, "guard_name" => "web"]);
}
App\Models\User::factory()->create(["name" => "Ada", "email" => "ada@example.com", "password" => "secret"])
    ->givePermissionTo(["customers.view", "customers.create", "customers.update", "customers.delete", "elyra.views.share"]);
$bob = App\Models\User::factory()->create(["name" => "Bob", "email" => "bob@example.com", "password" => "secret"]);
$bob->givePermissionTo("customers.view");
$cy = App\Models\User::factory()->create(["name" => "Cy", "email" => "cy@example.com", "password" => "secret"]);
$cy->givePermissionTo("customers.view");
// RFC 0102: Support is Bob and Cy; Finance is Cy.
Elyra\Backend\Teams\Team::create(["name" => "Support"])->users()->attach([$bob->id, $cy->id]);
Elyra\Backend\Teams\Team::create(["name" => "Finance"])->users()->attach([$cy->id]);
' >/dev/null
# RFC 0024: a release to offer, 2.0.0 for every platform, as
# `php artisan elyra:release` puts it on the disk.
python3 -c 'import sys; sys.stdout.buffer.write(b"PK\x03\x04" + bytes(i % 251 for i in range(4096)))' > release.zip
for platform in macos-aarch64 macos-x86_64 windows-x86_64 linux-x86_64; do
  cp release.zip "App-2.0.0-$platform.zip"
  php artisan elyra:release "App-2.0.0-$platform.zip" 2.0.0 "$platform" --notes="- Faster search" >/dev/null
  rm "App-2.0.0-$platform.zip"
done
rm release.zip

echo "laravel-backend: ready in $dir (ada@example.com / secret, bob@example.com / secret, cy@example.com / secret)"
