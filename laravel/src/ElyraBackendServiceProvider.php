<?php

namespace Elyra\Backend;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Console\AwayCommand;
use Elyra\Backend\Console\ContractCommand;
use Elyra\Backend\Console\DueCommand;
use Elyra\Backend\Console\StageMovesCommand;
use Elyra\Backend\Console\PruneHistoryCommand;
use Elyra\Backend\Console\ReleaseCommand;
use Elyra\Backend\Console\SendRemindersCommand;
use Elyra\Backend\Events\AbilitiesChanged;
use Elyra\Backend\Http\Controllers\AbilitiesController;
use Elyra\Backend\Http\Controllers\ActivityController;
use Elyra\Backend\Http\Controllers\ApprovalsController;
use Elyra\Backend\Http\Controllers\AssistantController;
use Elyra\Backend\Http\Controllers\AwayController;
use Elyra\Backend\Http\Controllers\BroadcastingController;
use Elyra\Backend\Http\Controllers\CommentsController;
use Elyra\Backend\Http\Controllers\HistoryController;
use Elyra\Backend\Http\Controllers\InboxController;
use Elyra\Backend\Http\Controllers\NotificationController;
use Elyra\Backend\Http\Controllers\PeopleController;
use Elyra\Backend\Http\Controllers\RemindersController;
use Elyra\Backend\Http\Controllers\StagesController;
use Elyra\Backend\Http\Controllers\TeamsController;
use Elyra\Backend\Http\Controllers\TranscriptionController;
use Elyra\Backend\Http\Controllers\UpdateController;
use Elyra\Backend\Http\Controllers\ViewsController;
use Elyra\Backend\Http\Controllers\WatchersController;
use Elyra\Backend\Http\Middleware\Idempotent;
use Elyra\Backend\Lists\ElyraDestroyMany;
use Elyra\Backend\Lists\ElyraList;
use Elyra\Backend\Lists\ElyraRestoreMany;
use Elyra\Backend\Lists\ElyraUpdateMany;
use Elyra\Backend\Stages\Stages;
use Elyra\Backend\Watchers\Watchers;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Foundation\Console\AboutCommand;
use Illuminate\Http\Request;
use Illuminate\Routing\Router;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\ServiceProvider;
use Illuminate\Validation\ValidationException;

/**
 * Opt-in routes for an Elyra desktop app, as docs/backend.md gives them.
 * Nothing is registered until routes/api.php calls a macro.
 */
class ElyraBackendServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->mergeConfigFrom(__DIR__.'/../config/elyra.php', 'elyra');
        $this->app->singleton(Releases::class);
    }

    public function boot(): void
    {
        $this->publishes([__DIR__.'/../config/elyra.php' => config_path('elyra.php')], 'elyra-config');
        // The saved views' table (RFC 0076), for an app that wants to edit it.
        $this->publishes([__DIR__.'/../database/migrations/2026_11_29_000000_create_elyra_views_table.php' => database_path('migrations/2026_11_29_000000_create_elyra_views_table.php')], 'elyra-views');
        // A record's history (RFC 0089).
        $this->publishes([__DIR__.'/../database/migrations/history' => database_path('migrations')], 'elyra-history');
        // Comments on a record (RFC 0092).
        $this->publishes([__DIR__.'/../database/migrations/comments' => database_path('migrations')], 'elyra-comments');
        $this->publishes([__DIR__.'/../database/migrations/approvals' => database_path('migrations')], 'elyra-approvals');
        $this->publishes([__DIR__.'/../database/migrations/reminders' => database_path('migrations')], 'elyra-reminders');
        $this->publishes([__DIR__.'/../database/migrations/watchers' => database_path('migrations')], 'elyra-watchers');
        $this->publishes([__DIR__.'/../database/migrations/away' => database_path('migrations')], 'elyra-away');
        $this->publishes([__DIR__.'/../database/migrations/due' => database_path('migrations')], 'elyra-due');

        $this->app->make(Router::class)->aliasMiddleware('elyra.idempotent', Idempotent::class);

        /*
         * `->elyraList($request, [...])` on any Eloquent query (RFC 0071): the
         * search, filters, sort and page an Elyra `Table` sends, through the
         * options' allowlists, and `totals` over every matching row.
         */
        Builder::macro('elyraList', function (Request $request, array $options = []) {
            /** @var Builder $this */
            return ElyraList::apply($this, $request, $options);
        });

        /*
         * `->elyraUpdateMany($request, [...])` on any Eloquent query (RFC
         * 0086): a desktop's set of many rows, `{ ids, values }`, through the
         * options' `columns` and `rules`, each row's policy, one transaction.
         */
        Builder::macro('elyraUpdateMany', function (Request $request, array $options = []) {
            /** @var Builder $this */
            return ElyraUpdateMany::apply($this, $request, $options);
        });

        /*
         * `->elyraDestroyMany($request)` on any Eloquent query (RFC 0087): a
         * desktop's delete of many rows, `{ ids }`, each row's policy, one
         * transaction.
         */
        Builder::macro('elyraDestroyMany', function (Request $request, array $options = []) {
            /** @var Builder $this */
            return ElyraDestroyMany::apply($this, $request, $options);
        });

        /*
         * `->elyraRestoreMany($request)` on a SoftDeletes model's query (RFC
         * 0088): a desktop's restore of many deleted rows, `{ ids }`, each
         * row's policy, one transaction.
         */
        Builder::macro('elyraRestoreMany', function (Request $request, array $options = []) {
            /** @var Builder $this */
            return ElyraRestoreMany::apply($this, $request, $options);
        });

        if ($this->app->runningInConsole()) {
            $this->commands([ContractCommand::class, ReleaseCommand::class, PruneHistoryCommand::class, SendRemindersCommand::class, AwayCommand::class, DueCommand::class, StageMovesCommand::class]);
            // `php artisan about`: which Elyra release this is (RFC 0057).
            AboutCommand::add('Elyra', fn () => ['Version' => ElyraBackend::VERSION]);
        }

        /*
         * POST /sanctum/token (email, password, device_name) answers the plain-text
         * token, DELETE /sanctum/token revokes it and GET /user is the signed-in user:
         * Elyra's Backend::new(url) defaults, under routes/api.php's /api prefix.
         * The user model needs Sanctum's HasApiTokens.
         */
        Route::macro('elyraAuth', function (?string $userModel = null) {
            $userModel ??= config('auth.providers.users.model', 'App\\Models\\User');

            Route::post('/sanctum/token', function (Request $request) use ($userModel) {
                $request->validate([
                    'email' => 'required|email',
                    'password' => 'required',
                    'device_name' => 'required',
                ]);
                $user = $userModel::where('email', $request->email)->first();
                if (! $user || ! Hash::check($request->password, $user->password)) {
                    throw ValidationException::withMessages([
                        'email' => ['The provided credentials are incorrect.'],
                    ]);
                }

                return $user->createToken($request->device_name)->plainTextToken;
            });

            Route::middleware('auth:sanctum')->group(function () {
                Route::delete('/sanctum/token', fn (Request $request) => $request->user()->currentAccessToken()->delete());
                Route::get('/user', fn (Request $request) => $request->user());
            });
        });

        /*
         * GET /notifications (the paginator with `unread`), POST /notifications/read-all
         * and POST /notifications/{id}/read, as Backend::notifications() reads them.
         * Call it inside your auth:sanctum group.
         */
        Route::macro('elyraNotifications', function () {
            Route::get('/notifications', [NotificationController::class, 'index']);
            Route::post('/notifications/read-all', [NotificationController::class, 'readAll']);
            Route::post('/notifications/{id}/read', [NotificationController::class, 'read']);
        });

        /*
         * GET /abilities: what the signed-in user may do, as Backend::abilities()
         * reads it (RFC 0010). Call it inside your auth:sanctum group.
         */
        /*
         * A list's saved views on the server (RFC 0076): the user's own on
         * every machine, and the team's shared. Inside `auth:sanctum`, with
         * `ElyraBackend::views()` in a provider for the table.
         */
        Route::macro('elyraViews', function () {
            Route::get('/elyra/views', [ViewsController::class, 'index']);
            Route::post('/elyra/views', [ViewsController::class, 'store']);
            Route::put('/elyra/views/{id}', [ViewsController::class, 'update']);
            Route::delete('/elyra/views/{id}', [ViewsController::class, 'destroy']);
        });

        /*
         * GET /{resource}/{id}/history for each model named (RFC 0089): a
         * record's history, kept by `ElyraHistory`, through the model's
         * `view` policy. Inside `auth:sanctum`:
         *
         *     Route::elyraHistory(['invoices' => Invoice::class]);
         *
         * And a value put back from it (RFC 0091), `POST
         * /{resource}/{id}/history/{line}/put-back` and `POST
         * /{resource}/history/batches/{batch}/put-back`, through the
         * `update` policy; `putBack: false` leaves them out.
         */
        Route::macro('elyraHistory', function (array $models, bool $putBack = true) {
            foreach ($models as $resource => $model) {
                $path = '/'.trim($resource, '/');
                Route::get($path.'/{id}/history', fn (Request $request, string $id) => HistoryController::answer($request, $model, $id));
                if ($putBack) {
                    Route::post($path.'/{id}/history/{line}/put-back', fn (Request $request, string $id, string $line) => HistoryController::putBack($request, $model, $id, $line))
                        ->whereNumber('line');
                    Route::post($path.'/history/batches/{batch}/put-back', fn (Request $request, string $batch) => HistoryController::putBackBatch($request, $model, $batch))
                        ->where('batch', '[A-Za-z0-9-]+');
                }
            }
        });

        /*
         * GET /elyra/activity, /elyra/activity/batches/{batch} and
         * /elyra/activity/users (RFC 0090): every record's history in one
         * place, for the models named, each only for a user its `viewAny`
         * lets list them; /elyra/activity/comments (RFC 0093) the comments
         * on the ones with `ElyraComments`. Inside `auth:sanctum`:
         *
         *     Route::elyraActivity(['invoices' => Invoice::class, 'customers' => Customer::class]);
         */
        Route::macro('elyraActivity', function (array $models) {
            Route::get('/elyra/activity', fn (Request $request) => ActivityController::index($request, $models));
            Route::get('/elyra/activity/comments', fn (Request $request) => ActivityController::comments($request, $models));
            Route::get('/elyra/activity/users', fn (Request $request) => ActivityController::users($request, $models));
            Route::get('/elyra/activity/batches/{batch}', fn (Request $request, string $batch) => ActivityController::batch($request, $models, $batch))
                ->where('batch', '[A-Za-z0-9-]+');
        });

        /*
         * Teams (RFC 0102): `GET /elyra/teams?search=` (20 at most), `?ids[]=`
         * to name them, `?mine=1` the user's own, the ones the `elyra.teams`
         * gate lets the user see (any, unless the app defines it); and for
         * each model named, `POST /{resource}/{id}/take`: one of its team
         * takes it. Inside `auth:sanctum`:
         *
         *     Route::elyraTeams(['cases' => CaseFile::class]);
         */
        Route::macro('elyraTeams', function (array $models = []) {
            if (! Gate::has('elyra.teams')) {
                Gate::define('elyra.teams', fn ($user, $team = null) => true);
            }
            Route::get('/elyra/teams', fn (Request $request) => TeamsController::index($request));
            foreach ($models as $resource => $model) {
                Route::post('/'.trim($resource, '/').'/{id}/take', fn (Request $request, string $id) => TeamsController::take($request, $model, $id));
            }
        });

        /*
         * A record's stage (RFC 0107), for each model named (with
         * `ElyraStages`): `GET /elyra/stages/{resource}` (`{ stages, counts }`,
         * through `viewAny`; not under the resource, where its `show` is), `GET /{resource}/{id}/stage` (`{ stage, label,
         * closed, next }`, the stages the user may move it to) and `POST` (`{
         * to }`) to move it, by the stage's ways, ability and approval.
         * Inside `auth:sanctum`:
         *
         *     Route::elyraStages(['cases' => CaseFile::class]);
         */
        Route::macro('elyraStages', function (array $models) {
            foreach ($models as $resource => $model) {
                Stages::resource($model, $resource);
                $path = '/'.trim($resource, '/');
                Route::get('/elyra/stages'.$path, fn (Request $request) => StagesController::index($request, $model));
                Route::get($path.'/{id}/stage', fn (Request $request, string $id) => StagesController::show($request, $model, $id));
                Route::post($path.'/{id}/stage', fn (Request $request, string $id) => StagesController::move($request, $model, $id));
            }
        });

        /*
         * Away (RFC 0105): `GET /elyra/away` (`{ away, standing_in_for }`),
         * `PUT` (`{ stand_in, starts_at, ends_at, note }`) and `DELETE` to be
         * back; and someone else's, `PUT` and `DELETE /elyra/away/{user}`,
         * when the `elyra.away-for` gate allows it (denied unless the app
         * defines it). Inside `auth:sanctum`, with `ElyraBackend::away()`:
         *
         *     Route::elyraAway();
         */
        Route::macro('elyraAway', function () {
            if (! Gate::has('elyra.away-for')) {
                Gate::define('elyra.away-for', fn ($user, $person = null) => false);
            }
            if (! Gate::has('elyra.people')) {
                Gate::define('elyra.people', fn ($user, $person = null) => true);
            }
            Route::get('/elyra/away', fn (Request $request) => AwayController::show($request));
            Route::put('/elyra/away', fn (Request $request) => AwayController::update($request));
            Route::delete('/elyra/away', fn (Request $request) => AwayController::destroy($request));
            Route::put('/elyra/away/{user}', fn (Request $request, string $user) => AwayController::updateFor($request, $user));
            Route::delete('/elyra/away/{user}', fn (Request $request, string $user) => AwayController::destroyFor($request, $user));
        });

        /*
         * The people a record may be assigned to (RFC 0096): `GET
         * /elyra/people?search=` (20 at most) or `?ids[]=` (to name them),
         * the users the `elyra.people` gate lets the user see (any, unless
         * the app defines it). Inside `auth:sanctum`:
         *
         *     Route::elyraPeople();
         */
        Route::macro('elyraPeople', function () {
            if (! Gate::has('elyra.people')) {
                Gate::define('elyra.people', fn ($user, $person = null) => true);
            }
            Route::get('/elyra/people', fn (Request $request) => PeopleController::index($request));
        });

        /*
         * Reminders on records (RFC 0095), for each model named: `GET` and
         * `POST /{resource}/{id}/reminders` (the user's own on the record,
         * through the model's `view` policy); and the user's own, `GET
         * /elyra/reminders`, `PATCH` (`{ at }` to snooze, `{ done: true }`)
         * and `DELETE /elyra/reminders/{id}`. Inside `auth:sanctum`:
         *
         *     Route::elyraReminders(['invoices' => Invoice::class]);
         */
        Route::macro('elyraReminders', function (array $models) {
            foreach ($models as $resource => $model) {
                $path = '/'.trim($resource, '/').'/{id}/reminders';
                Route::get($path, fn (Request $request, string $id) => RemindersController::index($request, $resource, $model, $id));
                Route::post($path, fn (Request $request, string $id) => RemindersController::store($request, $resource, $model, $id));
            }
            Route::get('/elyra/reminders', fn (Request $request) => RemindersController::mine($request));
            Route::patch('/elyra/reminders/{id}', fn (Request $request, string $id) => RemindersController::update($request, $id))
                ->whereNumber('id');
            Route::delete('/elyra/reminders/{id}', fn (Request $request, string $id) => RemindersController::destroy($request, $id))
                ->whereNumber('id');
        });

        /*
         * Who watches a record (RFC 0094), for each model named: `GET
         * /{resource}/{id}/watchers` (`{ watching, count }`), `PUT` to
         * watch, `DELETE` to stop; through the model's `view` policy. A
         * watcher is told when someone else changes the record or comments
         * on it. Inside `auth:sanctum`:
         *
         *     Route::elyraWatchers(['invoices' => Invoice::class]);
         */
        Route::macro('elyraWatchers', function (array $models) {
            foreach ($models as $resource => $model) {
                Watchers::resource($model, $resource);
                $path = '/'.trim($resource, '/').'/{id}/watchers';
                Route::get($path, fn (Request $request, string $id) => WatchersController::show($request, $model, $id));
                Route::put($path, fn (Request $request, string $id) => WatchersController::update($request, $model, $id, true));
                Route::delete($path, fn (Request $request, string $id) => WatchersController::update($request, $model, $id, false));
            }
        });

        /*
         * The user's inbox (RFC 0099), across the models named: `GET
         * /elyra/inbox` (`{ waiting, assigned, reminders, counts }`, each
         * section its first 50, newest first) and `GET /elyra/inbox/counts`;
         * each record through its `view` policy. Inside `auth:sanctum`:
         *
         *     Route::elyraInbox(['invoices' => Invoice::class, 'cases' => CaseFile::class]);
         */
        Route::macro('elyraInbox', function (array $models) {
            Route::get('/elyra/inbox', fn (Request $request) => InboxController::index($request, $models));
            Route::get('/elyra/inbox/counts', fn (Request $request) => InboxController::counts($request, $models));
        });

        /*
         * A record's approval (RFC 0097), for each model named: `GET
         * /{resource}/{id}/approval` (`{ approval, can }`), `POST` to ask
         * (`{ person, note }`, the `update` policy), `POST .../approve` and
         * `.../decline` (`{ reason }`) by the person asked, `DELETE` to
         * withdraw by the one who asked; and many at once, `POST
         * /{resource}/approvals/approve` and `.../decline` (`{ ids, reason }`,
         * RFC 0100). Inside `auth:sanctum`:
         *
         *     Route::elyraApprovals(['invoices' => Invoice::class]);
         */
        Route::macro('elyraApprovals', function (array $models) {
            foreach ($models as $resource => $model) {
                Approvals::resource($model, $resource);
                $path = '/'.trim($resource, '/').'/{id}/approval';
                Route::get($path, fn (Request $request, string $id) => ApprovalsController::show($request, $model, $id));
                Route::post($path, fn (Request $request, string $id) => ApprovalsController::ask($request, $model, $id));
                Route::post($path.'/approve', fn (Request $request, string $id) => ApprovalsController::decide($request, $model, $id, true));
                Route::post($path.'/decline', fn (Request $request, string $id) => ApprovalsController::decide($request, $model, $id, false));
                Route::delete($path, fn (Request $request, string $id) => ApprovalsController::withdraw($request, $model, $id));
                // RFC 0100: many at once, each that waits for the user.
                $many = '/'.trim($resource, '/').'/approvals';
                Route::post($many.'/approve', fn (Request $request) => ApprovalsController::decideMany($request, $model, true));
                Route::post($many.'/decline', fn (Request $request) => ApprovalsController::decideMany($request, $model, false));
            }
        });

        /*
         * A record's comments (RFC 0092), for each model named: `GET` and
         * `POST /{resource}/{id}/comments`, `GET .../comments/people` (who
         * may be mentioned: users who may see the record), `PATCH` and `DELETE
         * /{resource}/{id}/comments/{comment}`. Read and posted through the
         * model's `view` policy, changed by their author or a user who may
         * `comments.moderate`. Inside `auth:sanctum`:
         *
         *     Route::elyraComments(['invoices' => Invoice::class]);
         */
        Route::macro('elyraComments', function (array $models) {
            foreach ($models as $resource => $model) {
                $path = '/'.trim($resource, '/').'/{id}/comments';
                Route::get($path, fn (Request $request, string $id) => CommentsController::index($request, $model, $id));
                Route::get($path.'/people', fn (Request $request, string $id) => CommentsController::people($request, $model, $id));
                Route::post($path, fn (Request $request, string $id) => CommentsController::store($request, $resource, $model, $id));
                Route::patch($path.'/{comment}', fn (Request $request, string $id, string $comment) => CommentsController::update($request, $resource, $model, $id, $comment))
                    ->whereNumber('comment');
                Route::delete($path.'/{comment}', fn (Request $request, string $id, string $comment) => CommentsController::destroy($request, $resource, $model, $id, $comment))
                    ->whereNumber('comment');
            }
        });

        Route::macro('elyraAbilities', function () {
            Route::get('/abilities', AbilitiesController::class);
        });

        /*
         * POST /elyra/assistant/v1/messages: the desktop's assistant reaches
         * Claude through the server, which adds its key and caps what may be
         * asked, as Backend::assistant() expects (RFC 0011). Call it inside
         * your auth:sanctum group; the key is config('elyra.assistant.key').
         */
        Route::macro('elyraAssistant', function () {
            Route::post('/elyra/assistant/v1/messages', AssistantController::class);
        });

        /*
         * POST /elyra/transcription/v1/audio/transcriptions: the desktop's
         * recordings become text through the server, which adds its OpenAI
         * key and caps what may be sent, as Backend::transcription() expects
         * (RFC 0032). Call it inside your auth:sanctum group; the key is
         * config('elyra.transcription.key').
         */
        Route::macro('elyraTranscription', function () {
            Route::post('/elyra/transcription/v1/audio/transcriptions', TranscriptionController::class);
        });

        /*
         * GET /desktop/broadcasting: the Reverb or Pusher settings the desktop
         * connects with, as Backend::broadcasting_from("/api/desktop/broadcasting")
         * reads them (RFC 0021). Call it inside your auth:sanctum group; the
         * channel auth route stays bootstrap/app.php's withBroadcasting(..).
         */
        Route::macro('elyraBroadcasting', function () {
            Route::get('/desktop/broadcasting', BroadcastingController::class);
        });

        /*
         * GET /desktop/update and GET /desktop/download/{file}: the desktop's
         * updates from this server, as UpdaterConfig::from_backend("/api/desktop/update", ..)
         * reads them (RFC 0024), from the releases `php artisan elyra:release`
         * put on config('elyra.updates.disk'). Call it inside your auth:sanctum
         * group: only a signed-in user gets the app.
         */
        Route::macro('elyraUpdates', function () {
            Route::get('/desktop/update', [UpdateController::class, 'check']);
            Route::get('/desktop/download/{file}', [UpdateController::class, 'download'])
                ->where('file', '[A-Za-z0-9._-]+')
                ->name('elyra.desktop.download');
        });

        /*
         * spatie/laravel-permission tells when a role or permission is given or
         * taken (with its events enabled, `permission.events_enabled`): the
         * desktop of that user reads its abilities again.
         */
        foreach ([
            'Spatie\\Permission\\Events\\RoleAttachedEvent',
            'Spatie\\Permission\\Events\\RoleDetachedEvent',
            'Spatie\\Permission\\Events\\PermissionAttachedEvent',
            'Spatie\\Permission\\Events\\PermissionDetachedEvent',
        ] as $event) {
            if (class_exists($event)) {
                Event::listen($event, function ($changed) {
                    $model = $changed->model ?? null;
                    if ($model instanceof \Illuminate\Database\Eloquent\Model && method_exists($model, 'getAllPermissions')) {
                        // Telling the desktop mustn't undo the change: it also
                        // reads them again on focus and on reconnect.
                        try {
                            broadcast(new AbilitiesChanged($model));
                        } catch (\Throwable $e) {
                            report($e);
                        }
                    }
                });
            }
        }
    }
}
