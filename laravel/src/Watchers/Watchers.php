<?php

namespace Elyra\Backend\Watchers;

use Elyra\Backend\Concerns\ElyraWatchers;
use Elyra\Backend\Notifications\RecordChanged;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;

/**
 * Who watches a record (RFC 0094), in `elyra_watchers`, and the notices
 * they get: after a history line (`History::record`) or a comment, each
 * watcher but the one who did it, who may still `view` the record, gets
 * `RecordChanged`. A many-row write (`History::batch`) is one notice per
 * watcher.
 */
final class Watchers
{
    /** The table the watchers are kept in (the package's migration). */
    public const TABLE = 'elyra_watchers';

    /** Each model's resource name, as `Route::elyraWatchers()` names it: for a notice's link. */
    private static array $resources = [];

    /** @var list<array{0: Model, 1: string, 2: array}>|null The batch's changes, told once it's written. */
    private static ?array $batched = null;

    /** `$class`'s records are at `/{$resource}/{id}`. */
    public static function resource(string $class, string $resource): void
    {
        self::$resources[$class] = trim($resource, '/');
    }

    /** Whether `$model`'s records may be watched. */
    public static function watches(Model $model): bool
    {
        return in_array(ElyraWatchers::class, class_uses_recursive($model), true);
    }

    /** `$userId` watches `$model` from now on. */
    public static function watch(Model $model, string $userId): void
    {
        DB::table(self::TABLE)->insertOrIgnore([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'user_id' => $userId,
            'since' => time(),
        ]);
    }

    /** `$userId` stops watching `$model`. */
    public static function unwatch(Model $model, string $userId): void
    {
        self::of($model)->where('user_id', $userId)->delete();
    }

    /** `{ watching, count }` for `$user`. */
    public static function state(Model $model, $user): array
    {
        $id = $user ? (string) $user->getAuthIdentifier() : null;

        return [
            'watching' => $id !== null && self::of($model)->where('user_id', $id)->exists(),
            'count' => self::of($model)->count(),
        ];
    }

    /** After a history line: the watchers are told, or the batch keeps it. */
    public static function changed(Model $model, string $action, array $changes): void
    {
        if (! self::watches($model)) {
            return;
        }
        $actor = auth()->user();
        if ($action === 'created') {
            // Its maker watches it; nobody else does yet.
            if ($actor && config('elyra.watchers.auto.created', true)) {
                self::watch($model, (string) $actor->getAuthIdentifier());
            }

            return;
        }
        if (self::$batched !== null) {
            self::$batched[] = [$model, $action, $changes];

            return;
        }
        [$title, $body] = self::said($model, $action, $changes, $actor);
        self::tell($model, $title, $body, ['action' => $action], $actor);
    }

    /**
     * After a comment: its author (and the people it mentions who may see
     * the record) watch it, and the others are told; `$told` (the people a
     * mention notified) aren't told twice.
     */
    public static function commented(Model $model, array $comment, array $told, $author): void
    {
        if (! self::watches($model)) {
            return;
        }
        $body = preg_replace('/@\[([^\[\]\n]+)\]\(([^()\s]+)\)/', '@$1', $comment['body']);
        self::tell($model, __(':name commented on :one :title', [
            'name' => self::nameOf($author),
            'one' => self::nameOf($model, 'watchedName'),
            'title' => self::titleOf($model),
        ]), mb_strimwidth(strtok($body, "\n") ?: '', 0, 200, '…'), ['action' => 'commented', 'comment' => $comment['id']], $author, $told);

        if ($author && config('elyra.watchers.auto.commented', true)) {
            self::watch($model, (string) $author->getAuthIdentifier());
        }
        if (config('elyra.watchers.auto.mentioned', true)) {
            $users = config('auth.providers.users.model', 'App\\Models\\User');
            foreach ($comment['mentions'] as $mention) {
                $user = $users::find($mention['id']);
                if ($user && Gate::forUser($user)->allows('view', $model)) {
                    self::watch($model, (string) $mention['id']);
                }
            }
        }
    }

    /** Collect a many-row write's changes (`History::batch`). */
    public static function collect(): void
    {
        self::$batched = [];
    }

    /** The batch is written: each watcher of its rows is told once, per model. */
    public static function flush(): void
    {
        $changed = self::$batched ?? [];
        self::$batched = null;
        if ($changed === []) {
            return;
        }
        $actor = auth()->user();
        $actorId = $actor ? (string) $actor->getAuthIdentifier() : null;
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        // By model, each watcher's rows.
        $byClass = [];
        foreach ($changed as [$model, $action, $changes]) {
            $byClass[get_class($model)][(string) $model->getKey()] = [$model, $action, $changes];
        }
        foreach ($byClass as $rows) {
            $first = reset($rows)[0];
            $watching = DB::table(self::TABLE)
                ->where('model', $first->getTable())
                ->whereIn('record', array_keys($rows))
                ->get(['record', 'user_id'])
                ->groupBy('user_id');
            foreach ($watching as $userId => $records) {
                if ((string) $userId === $actorId || ! ($user = $users::find($userId))) {
                    continue;
                }
                $mine = $records->map(fn ($r) => $rows[$r->record])
                    ->filter(fn ($row) => Gate::forUser($user)->allows('view', $row[0]))
                    ->values();
                if ($mine->isEmpty()) {
                    continue;
                }
                if ($mine->count() === 1) {
                    [$model, $action, $changes] = $mine[0];
                    [$title, $body] = self::said($model, $action, $changes, $actor);
                    self::send($user, $model, $title, $body, ['action' => $action]);

                    continue;
                }
                [$model, $action] = $mine[0];
                $key = match ($action) {
                    'deleted' => ':name deleted :count :many you watch',
                    'restored' => ':name restored :count :many you watch',
                    default => ':name changed :count :many you watch',
                };
                $fields = collect($mine)->flatMap(fn ($row) => array_keys($row[2]))->unique()
                    ->map(fn ($f) => self::label($f))->implode(', ');
                self::send($user, $model, __($key, [
                    'name' => self::nameOf($actor),
                    'count' => $mine->count(),
                    'many' => self::nameOf($model, 'watchedNames'),
                ]), $fields, ['action' => $action, 'count' => $mine->count(), 'record' => null], '/'.self::resourceOf($model));
            }
        }
    }

    /** The batch failed: nothing to tell. */
    public static function discard(): void
    {
        self::$batched = null;
    }

    /** A notice's title and body for one record's change. */
    private static function said(Model $model, string $action, array $changes, $actor): array
    {
        $words = [
            'name' => self::nameOf($actor),
            'one' => self::nameOf($model, 'watchedName'),
            'title' => self::titleOf($model),
        ];
        // A move from one stage to the next (RFC 0107): *Ada moved customer Acme to Solved*.
        if ($action === 'updated' && \Elyra\Backend\Stages\Stages::has($model) && array_keys($changes) === [$model->stageField()]) {
            $title = \Elyra\Backend\Stages\Stages::said($model, $changes[$model->stageField()][0], (string) $changes[$model->stageField()][1], $actor);

            return [$title[0], $title[1]];
        }
        $title = match ($action) {
            'deleted' => __(':name deleted :one :title', $words),
            'restored' => __(':name restored :one :title', $words),
            default => __(':name changed :one :title', $words),
        };
        $body = collect($changes)->map(fn ($change, $field) => self::label($field).': '
            .self::text($change[0]).' → '.self::text($change[1]))->implode('; ');

        return [$title, mb_strimwidth($body, 0, 200, '…')];
    }

    /** Each watcher of `$model` but `$actor` and `$skip`, who may still see it, is told. */
    private static function tell(Model $model, string $title, string $body, array $about, $actor, array $skip = []): void
    {
        $actorId = $actor ? (string) $actor->getAuthIdentifier() : null;
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        foreach (self::of($model)->pluck('user_id') as $userId) {
            $userId = (string) $userId;
            if ($userId === $actorId || in_array($userId, $skip, true)) {
                continue;
            }
            $user = $users::find($userId);
            if ($user && Gate::forUser($user)->allows('view', $model)) {
                self::send($user, $model, $title, $body, $about);
            }
        }
    }

    private static function send($user, Model $model, string $title, string $body, array $about, ?string $url = null): void
    {
        $url ??= '/'.self::resourceOf($model).'/'.$model->getKey();
        try {
            // A notice that can't be sent mustn't undo the write.
            $user->notify(new RecordChanged($title, $body, $url, $about + [
                'model' => self::resourceOf($model),
                'record' => (string) $model->getKey(),
            ]));
        } catch (\Throwable $e) {
            report($e);
        }
    }

    private static function of(Model $model)
    {
        return DB::table(self::TABLE)
            ->where('model', $model->getTable())
            ->where('record', (string) $model->getKey());
    }

    private static function resourceOf(Model $model): string
    {
        return self::$resources[get_class($model)] ?? $model->getTable();
    }

    private static function titleOf(Model $model): string
    {
        return method_exists($model, 'watchedTitle') ? $model->watchedTitle() : '#'.$model->getKey();
    }

    /** A user's name, or a model's word for its records. */
    private static function nameOf($of, string $word = ''): string
    {
        if ($of instanceof Model && $word !== '') {
            return method_exists($of, $word) ? $of->{$word}() : $of->getTable();
        }

        return $of ? (string) ($of->name ?? $of->email ?? __('Someone')) : __('The app');
    }

    private static function label(string $field): string
    {
        return ucfirst(str_replace('_', ' ', $field));
    }

    private static function text($value): string
    {
        if ($value === null || $value === '') {
            return '—';
        }
        if (is_bool($value)) {
            return $value ? __('Yes') : __('No');
        }
        $s = is_scalar($value) ? (string) $value : json_encode($value);

        return mb_strimwidth($s, 0, 60, '…');
    }
}
