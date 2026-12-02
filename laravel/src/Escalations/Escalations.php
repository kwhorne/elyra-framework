<?php

namespace Elyra\Backend\Escalations;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Assignments\Assignments;
use Elyra\Backend\Away\Away;
use Elyra\Backend\Due\Due;
use Elyra\Backend\Events\RecordEscalated as Escalated;
use Elyra\Backend\History\History;
use Elyra\Backend\Notifications\RecordEscalated;
use Elyra\Backend\Stages\Stages;
use Elyra\Backend\Teams\Teams;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;

/**
 * Escalation (RFC 0109): someone else told when work waits too long. A
 * record of `ElyraBackend::due()`'s models that's overdue by the model's
 * `$escalateAfter` (`'1 day'` unless it says), or an approval that has
 * waited `elyra.approvals.escalate_after`, is told once to whoever the
 * model's `escalateTo($why)` names (a user, users or a team), each for
 * that due date or that request. And (RFC 0111) a record of the models
 * `Route::elyraStages()` names that's been in a stage with `escalate`
 * longer than that, once per stay, to `escalateTo('stale')`. Nothing
 * moves: the work stays where it is. `elyra:due` runs it.
 */
final class Escalations
{
    /** Who was told what (the package's migration, with `elyra_due_told`). */
    public const TABLE = 'elyra_escalations';

    /** How long past due, unless the model says. */
    public const AFTER = 86400;

    /** Escalate what waits too long at `$now`: how many were told. */
    public static function tell(?int $now = null): int
    {
        if (! Schema::hasTable(self::TABLE)) {
            return 0;
        }
        $now ??= time();
        $told = 0;
        foreach (Due::models() as $resource => $class) {
            $model = new $class;
            if (! method_exists($model, 'escalateTo')) {
                continue;
            }
            $told += self::tellLate($resource, $class, $now);
            $told += self::tellWaiting($resource, $class, $now);
        }
        // Stuck in a stage (RFC 0111): the models with stages.
        foreach (Stages::resources() as $resource => $class) {
            if (method_exists($class, 'escalateTo')) {
                $told += self::tellStuck($resource, $class, $now);
            }
        }

        return $told;
    }

    /**
     * What's escalated to `$userId` of `$class`'s records and still late at
     * `$now`: each `{ record, why, late, at, holder }`, `late` the moment it
     * was due, asked or entered its stage, `holder` who has it (`{ id,
     * name, team }`, or null); a stuck one's `stage` too (`{ key, label }`).
     */
    public static function of(string $userId, string $class, int $now): array
    {
        if (! Schema::hasTable(self::TABLE)) {
            return [];
        }
        $model = new $class;
        $rows = DB::table(self::TABLE)->where('model', $model->getTable())->where('user_id', $userId)
            ->orderBy('id')->get()->groupBy('record');
        if ($rows->isEmpty()) {
            return [];
        }
        $query = $class::query()->whereKey($rows->keys()->all());
        self::open($query);
        $records = $query->get()->keyBy(fn ($r) => (string) $r->getKey());
        $waiting = method_exists($model, 'scopeApprovalState')
            ? Approvals::currentRows($model->getTable())->whereIn('record', $records->keys()->all())->where('state', 'waiting')
                ->get()->keyBy(fn ($r) => (string) $r->record)
            : collect();
        // Since when each is in its stage (RFC 0111), for the stuck ones.
        $since = Stages::has($model)
            ? Stages::sinceMany($model, $records->keys()->all(), $records->map(fn ($r) => (string) $r->getAttribute($r->stageField()))->all())
            : [];
        $out = [];
        foreach ($rows as $key => $told) {
            $record = $records[(string) $key] ?? null;
            if (! $record) {
                continue;
            }
            // The newest of each: one item for its due, its approval, its stay.
            foreach ($told->keyBy('why') as $why => $row) {
                $late = match ($why) {
                    'due' => self::stillLate($record, (int) $row->key, $now),
                    'approval' => self::stillWaiting($waiting[(string) $key] ?? null, (int) $row->key),
                    // Still in the stage it was stuck in, since the same moment.
                    'stale' => ($since[(string) $key] ?? null) === (int) $row->key ? (int) $row->key : null,
                    default => null,
                };
                if ($late === null) {
                    continue;
                }
                $out[] = [
                    'record' => $record, 'why' => $why, 'late' => $late, 'at' => (int) $row->at,
                    'holder' => $why === 'approval' ? self::approver($waiting[(string) $key]) : self::holder($record),
                ] + ($why === 'stale' ? ['stage' => Stages::shape($record, (string) $record->getAttribute($record->stageField()))] : []);
            }
        }

        return $out;
    }

    /** `'1 day'`, `'4 hours'` or seconds, as seconds; null when it can't be read. */
    public static function seconds(string|int|null $after): ?int
    {
        if ($after === null || $after === '') {
            return null;
        }
        if (is_int($after) || ctype_digit((string) $after)) {
            return (int) $after;
        }
        $at = strtotime('+'.ltrim(trim((string) $after), '+'), 0);

        return $at === false || $at < 0 ? null : $at;
    }

    /** `2 days`, `5 hours`: how long, as a notice says it. */
    public static function span(int $seconds): string
    {
        $days = intdiv(max(0, $seconds), 86400);
        if ($days >= 1) {
            return $days === 1 ? __('1 day') : __(':count days', ['count' => $days]);
        }
        $hours = max(1, intdiv(max(0, $seconds), 3600));

        return $hours === 1 ? __('1 hour') : __(':count hours', ['count' => $hours]);
    }

    /** The overdue records of `$class`, escalated by the model's rule. */
    private static function tellLate(string $resource, string $class, int $now): int
    {
        $model = new $class;
        if (Due::field($model) === null) {
            return 0;
        }
        $query = $class::query();
        Due::dueBefore($query, $now);
        self::open($query);
        $told = 0;
        foreach ($query->cursor() as $record) {
            $due = Due::at($record);
            if ($due === null || $now < self::escalatesAt($record, $due)) {
                continue;
            }
            $holder = self::holder($record);
            $words = ['one' => ucfirst(self::word($record)), 'title' => self::titleOf($record), 'late' => self::span($now - $due)];
            $title = __(':one :title is :late overdue: :holder', $words + ['holder' => self::holding($holder)]);
            $told += self::escalate($resource, $record, 'due', $due, $now, $title, $holder && ! $holder['team'] ? [$holder['id']] : []);
        }

        return $told;
    }

    /**
     * The records of `$class` in a stage with `escalate` for longer than
     * that (RFC 0111), since when its moves say; each stay told once.
     */
    private static function tellStuck(string $resource, string $class, int $now): int
    {
        $model = new $class;
        if (! Stages::has($model) || ! Stages::keeps()) {
            return 0;
        }
        $stages = Stages::of($model);
        $first = array_key_first($stages);
        $column = $model->qualifyColumn($model->stageField());
        $told = 0;
        foreach ($stages as $key => $stage) {
            if ($stage['escalate'] === null || $stage['closed']) {
                continue;
            }
            $query = $class::query()->where(function ($q) use ($column, $key, $first) {
                $q->where($column, $key);
                // A row with no stage yet is the first's.
                if ($key === $first) {
                    $q->orWhereNull($column);
                }
            });
            self::open($query);
            $query->chunkById(500, function ($records) use ($model, $key, $stage, $resource, $now, &$told) {
                $since = Stages::sinceMany($model, $records->modelKeys(), $records->mapWithKeys(fn ($r) => [(string) $r->getKey() => $key])->all());
                foreach ($records as $record) {
                    $at = $since[(string) $record->getKey()] ?? null;
                    if ($at === null || $now - $at < $stage['escalate']) {
                        continue;
                    }
                    $holder = self::holder($record);
                    $title = __(':one :title has been in :stage for :late: :holder', [
                        'one' => ucfirst(self::word($record)), 'title' => self::titleOf($record), 'stage' => $stage['label'],
                        'late' => self::span($now - $at), 'holder' => self::holding($holder),
                    ]);
                    $told += self::escalate($resource, $record, 'stale', $at, $now, $title, $holder && ! $holder['team'] ? [$holder['id']] : [], ['stage' => [null, $stage['label']]]);
                }
            });
        }

        return $told;
    }

    /** The approvals of `$class` that have waited `elyra.approvals.escalate_after`. */
    private static function tellWaiting(string $resource, string $class, int $now): int
    {
        $model = new $class;
        $after = self::seconds(config('elyra.approvals.escalate_after'));
        if ($after === null || ! method_exists($model, 'scopeApprovalState')) {
            return 0;
        }
        $rows = Approvals::currentRows($model->getTable())->where('state', 'waiting')->where('at', '<=', $now - $after)->get();
        if ($rows->isEmpty()) {
            return 0;
        }
        $query = $class::query()->whereKey($rows->pluck('record')->all());
        self::open($query);
        $records = $query->get()->keyBy(fn ($r) => (string) $r->getKey());
        $told = 0;
        foreach ($rows as $row) {
            $record = $records[(string) $row->record] ?? null;
            if (! $record) {
                continue;
            }
            $of = (string) $row->asked_of;
            // Who decides isn't told it's waiting for them: a team's people, or the person.
            $deciders = str_starts_with($of, 'team:')
                ? array_map(fn ($u) => (string) $u->getAuthIdentifier(), Teams::members(substr($of, 5)))
                : [$of];
            $title = __(':one :title has waited :late for :name\'s approval', [
                'one' => ucfirst(self::word($record)), 'title' => self::titleOf($record),
                'late' => self::span($now - (int) $row->at), 'name' => (string) $row->asked_of_name,
            ]);
            $told += self::escalate($resource, $record, 'approval', (int) $row->id, $now, $title, $deciders);
        }

        return $told;
    }

    /**
     * Tell whoever `escalateTo($why)` names, but not `$skip` (who has it, or
     * who decides), once each for `$key`: someone away is told through
     * their stand-in (RFC 0105), and nobody who can't `view` it. The
     * history's line names who was told. How many were.
     */
    private static function escalate(string $resource, Model $record, string $why, int $key, int $now, string $title, array $skip, array $line = []): int
    {
        $people = [];
        foreach (self::people($record->escalateTo($why)) as $user) {
            $id = (string) $user->getAuthIdentifier();
            if (($away = Away::of($id, $now)) && ($standIn = self::user($away['stand_in']['id']))) {
                [$user, $id] = [$standIn, (string) $standIn->getAuthIdentifier()];
            }
            if (in_array($id, $skip, true) || isset($people[$id]) || ! Gate::forUser($user)->allows('view', $record)) {
                continue;
            }
            $people[$id] = $user;
        }
        $told = [];
        foreach ($people as $id => $user) {
            $row = ['model' => $record->getTable(), 'record' => (string) $record->getKey(), 'why' => $why, 'key' => $key, 'user_id' => (string) $id];
            if (DB::table(self::TABLE)->where($row)->exists()) {
                continue;
            }
            DB::table(self::TABLE)->insert($row + ['at' => $now]);
            try {
                // A notice that can't be sent mustn't stop the others.
                $user->notify(new RecordEscalated($title, '/'.$resource.'/'.$record->getKey(), [
                    'model' => $resource, 'record' => (string) $record->getKey(), 'why' => $why,
                ]));
            } catch (\Throwable $e) {
                report($e);
            }
            $told[$id] = (string) ($user->name ?? $user->email ?? $id);
        }
        if ($told === []) {
            return 0;
        }
        History::note($record, 'escalated', ['why' => [null, $why], 'to' => [null, array_keys($told)]] + $line, $told);
        event(new Escalated($record, $why, array_values(array_intersect_key($people, $told))));

        return count($told);
    }

    /** When `$record`, due at `$due`, escalates: its `escalateAfter($due)`, or `$escalateAfter` past due. */
    private static function escalatesAt(Model $record, int $due): int
    {
        if (method_exists($record, 'escalateAfter')) {
            return (int) $record->escalateAfter($due);
        }
        $after = property_exists($record, 'escalateAfter') ? self::seconds((fn () => $this->escalateAfter)->call($record)) : null;

        return $due + ($after ?? self::AFTER);
    }

    /** A user, users, a team (its people) or null, as users. */
    private static function people(mixed $to): array
    {
        if ($to === null) {
            return [];
        }
        if (Teams::is($to)) {
            return Teams::members((string) $to->getKey());
        }
        if (is_iterable($to) && ! $to instanceof Model) {
            $out = [];
            foreach ($to as $one) {
                array_push($out, ...self::people($one));
            }

            return $out;
        }

        return $to instanceof Model && method_exists($to, 'getAuthIdentifier') ? [$to] : [];
    }

    /** Still open: the model's `scopeInbox` keeps it, and it isn't in a closed stage. */
    private static function open(Builder $query): void
    {
        if (method_exists($query->getModel(), 'scopeInbox')) {
            $query->inbox();
        }
        Stages::open($query);
    }

    /** The moment it was due, while it's still that date and past it; else null. */
    private static function stillLate(Model $record, int $key, int $now): ?int
    {
        $due = Due::at($record);

        return $due === $key && $now >= $due ? $due : null;
    }

    /** When the request was asked, while it's still the one waiting; else null. */
    private static function stillWaiting(?object $row, int $key): ?int
    {
        return $row && (int) $row->id === $key ? (int) $row->at : null;
    }

    /** Who has it: the person assigned, else the team it's given to, else null. */
    private static function holder(Model $record): ?array
    {
        $people = method_exists($record, 'assigneeFields') ? $record->assigneeFields() : [];
        $person = $people ? (string) $record->getAttribute($people[0]) : '';
        if ($person !== '') {
            return ['id' => $person, 'name' => Assignments::names([$person])[$person] ?? '#'.$person, 'team' => false];
        }
        $teams = method_exists($record, 'teamFields') ? $record->teamFields() : [];
        $team = $teams ? (string) $record->getAttribute($teams[0]) : '';

        return $team === '' ? null : ['id' => $team, 'name' => Teams::names([$team])[$team] ?? '#'.$team, 'team' => true];
    }

    /** Who decides the waiting approval: `{ id, name, team }`. */
    private static function approver(object $row): array
    {
        $of = (string) $row->asked_of;

        return ['id' => str_starts_with($of, 'team:') ? substr($of, 5) : $of, 'name' => (string) $row->asked_of_name, 'team' => str_starts_with($of, 'team:')];
    }

    /** *Grace has it*, *team Support has it*, *nobody has it*. */
    private static function holding(?array $holder): string
    {
        return match (true) {
            $holder === null => __('nobody has it'),
            $holder['team'] => __('team :name has it', ['name' => $holder['name']]),
            default => __(':name has it', ['name' => $holder['name']]),
        };
    }

    private static function user(string $id): ?Model
    {
        $users = config('auth.providers.users.model', 'App\\Models\\User');

        return $users::find($id);
    }

    private static function word(Model $record): string
    {
        foreach (['assignedName', 'approvalName'] as $method) {
            if (method_exists($record, $method)) {
                return $record->{$method}();
            }
        }

        return Str::lower(Str::snake(class_basename($record), ' '));
    }

    private static function titleOf(Model $record): string
    {
        foreach (['assignedTitle', 'approvalTitle'] as $method) {
            if (method_exists($record, $method)) {
                return (string) $record->{$method}();
            }
        }

        return '#'.$record->getKey();
    }
}
