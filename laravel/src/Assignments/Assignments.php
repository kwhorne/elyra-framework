<?php

namespace Elyra\Backend\Assignments;

use Elyra\Backend\Notifications\RecordAssigned;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\Gate;

/**
 * Who a record is assigned to (RFC 0096): a model's person fields, and the
 * notice the person assigned gets. A many-row write (`History::batch`) is
 * one notice per person.
 */
final class Assignments
{
    /** @var list<array{0: Model, 1: string}>|null The batch's assignments, told once it's written. */
    private static ?array $batched = null;

    /** Whether `$model` has person fields. */
    public static function assigns(Model $model): bool
    {
        return method_exists($model, 'assigneeFields') && $model->assigneeFields() !== [];
    }

    /** After a create or an update: each person newly assigned is told. */
    public static function changed(Model $model, bool $created): void
    {
        if (! self::assigns($model)) {
            return;
        }
        $actor = auth()->user();
        $actorId = $actor ? (string) $actor->getAuthIdentifier() : null;
        foreach ($model->assigneeFields() as $field) {
            if (! $created && ! $model->wasChanged($field)) {
                continue;
            }
            $person = $model->getAttribute($field);
            if ($person === null || $person === '' || (string) $person === $actorId) {
                continue;
            }
            if (self::$batched !== null) {
                self::$batched[] = [$model, (string) $person];

                continue;
            }
            self::tell([$model], (string) $person, $actor);
        }
    }

    /** Collect a many-row write's assignments (`History::batch`). */
    public static function collect(): void
    {
        self::$batched = [];
    }

    /** The batch is written: each person is told once, per model. */
    public static function flush(): void
    {
        $assigned = self::$batched ?? [];
        self::$batched = null;
        $byPerson = [];
        foreach ($assigned as [$model, $person]) {
            $byPerson[$person][get_class($model)][(string) $model->getKey()] = $model;
        }
        $actor = auth()->user();
        foreach ($byPerson as $person => $byClass) {
            foreach ($byClass as $models) {
                self::tell(array_values($models), (string) $person, $actor);
            }
        }
    }

    /** The batch failed: nothing to tell. */
    public static function discard(): void
    {
        self::$batched = null;
    }

    /** The person `$userId`, if they may see them, is told of `$models` (one model's). */
    private static function tell(array $models, string $userId, $actor): void
    {
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $user = $users::find($userId);
        if (! $user) {
            return;
        }
        $mine = array_values(array_filter($models, fn ($m) => Gate::forUser($user)->allows('view', $m)));
        if ($mine === []) {
            return;
        }
        $first = $mine[0];
        $name = $actor ? (string) ($actor->name ?? $actor->email ?? __('Someone')) : __('The app');
        $title = count($mine) === 1
            ? __(':name assigned you :one :title', ['name' => $name, 'one' => $first->assignedName(), 'title' => $first->assignedTitle()])
            : __(':name assigned you :count :many', ['name' => $name, 'count' => count($mine), 'many' => $first->assignedNames()]);
        $url = count($mine) === 1 ? $first->assignedUrl() : '/'.$first->getTable();
        try {
            $user->notify(new RecordAssigned($title, $url, [
                'model' => $first->getTable(),
                'record' => count($mine) === 1 ? (string) $first->getKey() : null,
                'count' => count($mine),
            ]));
        } catch (\Throwable $e) {
            // A notice that can't be sent mustn't undo the write.
            report($e);
        }
        // With RFC 0094's watchers, the person watches what they're given.
        if (class_exists(\Elyra\Backend\Watchers\Watchers::class)) {
            foreach ($mine as $model) {
                if (\Elyra\Backend\Watchers\Watchers::watches($model)) {
                    \Elyra\Backend\Watchers\Watchers::watch($model, $userId);
                }
            }
        }
    }

    /** The names of the users `$ids`, by id. */
    public static function names(array $ids): array
    {
        $ids = array_values(array_unique(array_filter(array_map('strval', $ids), fn ($id) => $id !== '')));
        if ($ids === []) {
            return [];
        }
        $users = config('auth.providers.users.model', 'App\\Models\\User');

        return $users::query()->whereKey($ids)->get()
            ->mapWithKeys(fn ($u) => [(string) $u->getAuthIdentifier() => (string) ($u->name ?? $u->email)])
            ->all();
    }
}
