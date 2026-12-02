<?php

namespace Elyra\Backend\Due;

use Elyra\Backend\Notifications\RecordDue;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;

/**
 * Due by (RFC 0106): a record's due field (`$dueField`), a date (due by
 * the end of that day in the app's timezone) or, when the model casts it
 * so, a date and time. What's overdue, the list's `due` filter, and
 * telling the person assigned the morning before and once when overdue.
 */
final class Due
{
    /** Who was told what (the package's migration). */
    public const TABLE = 'elyra_due_told';

    /** The `due` filter's values. */
    public const STATES = ['overdue', 'today', 'week', 'none'];

    /** The models `elyra:due` tells about, by resource. */
    private static array $models = [];

    /** `ElyraBackend::due([...])`: the models whose people are told. */
    public static function use(array $models): void
    {
        foreach ($models as $resource => $class) {
            self::$models[trim((string) $resource, '/')] = $class;
        }
    }

    /** The models `elyra:due` tells about (and escalates, RFC 0109), by resource. */
    public static function models(): array
    {
        return self::$models;
    }

    /** The model's due field, or null. */
    public static function field(Model $model): ?string
    {
        return method_exists($model, 'dueField') ? $model->dueField() : null;
    }

    /** Whether `$field` holds a date and time (the model casts it so), not a day. */
    public static function hasTime(Model $model, string $field): bool
    {
        $cast = strtolower((string) ($model->getCasts()[$field] ?? ''));

        return str_starts_with($cast, 'datetime') || str_starts_with($cast, 'immutable_datetime') || $cast === 'timestamp';
    }

    /** The moment `$model` is due, in Unix seconds, or null: a day's is the midnight after it. */
    public static function at(Model $model): ?int
    {
        $field = self::field($model);
        $raw = $field ? $model->getAttributes()[$field] ?? null : null;
        if ($raw === null || $raw === '') {
            return null;
        }
        $tz = config('app.timezone', 'UTC');
        try {
            if (self::hasTime($model, $field)) {
                return Carbon::parse((string) $raw, $tz)->getTimestamp();
            }

            return Carbon::parse(substr((string) $raw, 0, 10), $tz)->startOfDay()->addDay()->getTimestamp();
        } catch (\Throwable) {
            return null;
        }
    }

    /** `$query` narrowed to the records whose due field is any of `$states` (the list's `due` filter). */
    public static function filter(Builder $query, string $column, array $states, ?int $now = null): void
    {
        $states = array_values(array_intersect(self::STATES, array_filter($states, 'is_string')));
        if ($states === []) {
            return;
        }
        [$from, $today, $tomorrow, $week] = self::bounds($query->getModel(), $column, $now);
        $query->where(function (Builder $where) use ($states, $column, $from, $tomorrow, $week) {
            foreach ($states as $state) {
                match ($state) {
                    'overdue' => $where->orWhere(fn ($q) => $q->where($column, '<', $from)->where($column, '!=', '')),
                    'today' => $where->orWhere(fn ($q) => $q->where($column, '>=', $from)->where($column, '<', $tomorrow)),
                    'week' => $where->orWhere(fn ($q) => $q->where($column, '>=', $from)->where($column, '<', $week)),
                    'none' => $where->orWhere(fn ($q) => $q->whereNull($column)->orWhere($column, '')),
                };
            }
        });
    }

    /** `$query` narrowed to what's overdue. */
    public static function overdue(Builder $query, ?int $now = null): void
    {
        $field = self::field($query->getModel());
        if ($field === null) {
            $query->whereRaw('1 = 0');

            return;
        }
        self::filter($query, $field, ['overdue'], $now);
    }

    /** `$query` narrowed to what's due before `$at` (Unix seconds), overdue included. */
    public static function dueBefore(Builder $query, int $at): void
    {
        $model = $query->getModel();
        $field = self::field($model);
        if ($field === null) {
            $query->whereRaw('1 = 0');

            return;
        }
        $tz = config('app.timezone', 'UTC');
        $bound = self::hasTime($model, $field)
            ? Carbon::createFromTimestamp($at, $tz)->format('Y-m-d H:i:s')
            // A day is due by its end: due before `$at` when it ends by then.
            : Carbon::createFromTimestamp($at, $tz)->toDateString();
        $query->where($field, '<', $bound)->where($field, '!=', '');
    }

    /**
     * The column's bounds at `$now`, as it compares: overdue below the
     * first, today below the third, within a week below the fourth.
     */
    private static function bounds(Model $model, string $column, ?int $now): array
    {
        $at = Carbon::createFromTimestamp($now ?? time(), config('app.timezone', 'UTC'));
        $day = $at->copy()->startOfDay();
        $from = self::hasTime($model, $column) ? $at->format('Y-m-d H:i:s') : $day->toDateString();

        return [$from, $day->toDateString(), $day->copy()->addDay()->toDateString(), $day->copy()->addDays(7)->toDateString()];
    }

    /**
     * Tell each person assigned a record that's due: once the morning
     * before (`elyra.due.morning`, in the app's timezone) and once when it
     * passes, each for that due date and that person. A record the model's
     * `scopeInbox` leaves out, or with nobody, isn't told. How many told.
     */
    public static function tell(?int $now = null): int
    {
        if (! Schema::hasTable(self::TABLE)) {
            return 0;
        }
        $now ??= time();
        $tz = config('app.timezone', 'UTC');
        $today = Carbon::createFromTimestamp($now, $tz)->startOfDay();
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $told = 0;
        foreach (self::$models as $resource => $class) {
            $model = new $class;
            $field = self::field($model);
            $people = method_exists($model, 'assigneeFields') ? $model->assigneeFields() : [];
            if ($field === null || $people === []) {
                continue;
            }
            $person = $people[0];
            // Due by the end of tomorrow at the latest: the rest isn't told yet.
            $query = $class::query()->whereNotNull($person)->where($person, '!=', '');
            self::dueBefore($query, $today->copy()->addDays(2)->getTimestamp());
            if (method_exists($model, 'scopeInbox')) {
                $query->inbox();
            }
            // RFC 0107: a record in a closed stage is done, and isn't told.
            \Elyra\Backend\Stages\Stages::open($query);
            foreach ($query->cursor() as $record) {
                $due = self::at($record);
                if ($due === null) {
                    continue;
                }
                $kind = match (true) {
                    $now >= $due => 'overdue',
                    $now >= self::morningBefore($due, self::hasTime($record, $field)) => 'soon',
                    default => null,
                };
                if ($kind === null) {
                    continue;
                }
                $userId = (string) $record->getAttribute($person);
                $key = ['model' => $record->getTable(), 'record' => (string) $record->getKey(), 'kind' => $kind, 'due' => $due, 'user_id' => $userId];
                if (DB::table(self::TABLE)->where($key)->exists()) {
                    continue;
                }
                DB::table(self::TABLE)->insert($key + ['at' => $now]);
                $user = $users::find($userId);
                if (! $user || ! Gate::forUser($user)->allows('view', $record)) {
                    continue;
                }
                $words = ['one' => ucfirst(self::word($record)), 'title' => self::titleOf($record)];
                $dueDay = Carbon::createFromTimestamp(self::hasTime($record, $field) ? $due : $due - 1, $tz)->startOfDay();
                $title = match (true) {
                    $kind === 'overdue' => __(':one :title is overdue', $words),
                    $dueDay->equalTo($today) => __(':one :title is due today', $words),
                    default => __(':one :title is due tomorrow', $words),
                };
                try {
                    // A notice that can't be sent mustn't stop the others.
                    $user->notify(new RecordDue($title, '/'.$resource.'/'.$record->getKey(), [
                        'model' => $resource, 'record' => (string) $record->getKey(), 'kind' => $kind, 'due' => $due,
                    ]));
                    $told++;
                } catch (\Throwable $e) {
                    report($e);
                }
            }
        }

        return $told;
    }

    /** The morning before the day `$due` falls on: when the person is told it's coming. */
    private static function morningBefore(int $due, bool $hasTime): int
    {
        $tz = config('app.timezone', 'UTC');
        [$h, $m] = array_map('intval', explode(':', (string) config('elyra.due.morning', '08:00')) + [1 => 0]);
        $day = Carbon::createFromTimestamp($hasTime ? $due : $due - 1, $tz)->startOfDay();

        return $day->subDay()->setTime($h, $m)->getTimestamp();
    }

    private static function word(Model $record): string
    {
        return method_exists($record, 'assignedName') ? $record->assignedName() : $record->getTable();
    }

    private static function titleOf(Model $record): string
    {
        return method_exists($record, 'assignedTitle') ? $record->assignedTitle() : '#'.$record->getKey();
    }
}
