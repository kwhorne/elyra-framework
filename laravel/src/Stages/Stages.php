<?php

namespace Elyra\Backend\Stages;

use Elyra\Backend\Concerns\ElyraStages;
use Elyra\Backend\Escalations\Escalations;
use Elyra\Backend\Events\StageMoved;
use Elyra\Backend\Notifications\RecordChanged;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;

/**
 * A record's stage (RFC 0107): the stages its model declares
 * (`ElyraStages`), the ways between them, and the rules each keeps: a
 * stage's `next`, its `ability` (a policy ability, `update` without),
 * `approved` (only an approved record, RFC 0097) and `closed` (done: out
 * of the inbox and the due notices). Kept on every write, the move route
 * and the update alike; `Stages::force()` for a seeder or an import.
 */
final class Stages
{
    /** Each move (RFC 0110), with `ElyraBackend::stages()`. */
    public const MOVES = 'elyra_stage_moves';

    /** Whether the moves' table is there, once a process. */
    private static ?bool $keeps = null;

    /** Each model's resource name, as `Route::elyraStages()` names it: for a notice's link. */
    private static array $resources = [];

    /** While a `force()`'s callback runs: no rule is kept. */
    private static int $forced = 0;

    /** `$class`'s records are at `/{$resource}/{id}`. */
    public static function resource(string $class, string $resource): void
    {
        self::$resources[$class] = trim($resource, '/');
    }

    /** The models `Route::elyraStages()` names, by class. */
    public static function models(): array
    {
        return array_keys(self::$resources);
    }

    /** The models `Route::elyraStages()` names, by resource. */
    public static function resources(): array
    {
        return array_flip(self::$resources);
    }

    /** Whether `$model` has stages. */
    public static function has(Model|string $model): bool
    {
        return in_array(ElyraStages::class, class_uses_recursive($model), true);
    }

    /** Run `$write` with no stage rule kept: a seeder's, an import's, a migration's. */
    public static function force(callable $write): mixed
    {
        self::$forced++;
        try {
            return $write();
        } finally {
            self::$forced--;
        }
    }

    /**
     * The model's stages, in order: each `{ label, next, closed, approved,
     * ability, stale, escalate }`, `next` null when it may go anywhere,
     * `stale` the seconds in it that are too long (RFC 0110), `escalate`
     * the seconds after which someone is told (RFC 0111; `true` is its
     * `stale`), each or null.
     *
     * @return array<string, array{label: string, next: ?list<string>, closed: bool, approved: bool, ability: ?string, stale: ?int, escalate: ?int}>
     */
    public static function of(Model $model): array
    {
        $stages = [];
        foreach ($model->stageDefinitions() as $key => $stage) {
            if (is_int($key)) {
                // `['new', 'open', 'done']`: the keys alone.
                [$key, $stage] = [(string) $stage, []];
            }
            $stage = (array) $stage;
            $stages[(string) $key] = [
                'label' => __($stage['label'] ?? Str::ucfirst(str_replace(['_', '-'], ' ', (string) $key))),
                'next' => array_key_exists('next', $stage) ? array_values(array_map('strval', (array) $stage['next'])) : null,
                'closed' => (bool) ($stage['closed'] ?? false),
                'approved' => (bool) ($stage['approved'] ?? false),
                'ability' => isset($stage['ability']) ? (string) $stage['ability'] : null,
                'stale' => $stale = isset($stage['stale']) ? Escalations::seconds($stage['stale']) : null,
                'escalate' => match (true) {
                    ! isset($stage['escalate']) || $stage['escalate'] === false => null,
                    $stage['escalate'] === true => $stale,
                    default => Escalations::seconds($stage['escalate']),
                },
            ];
        }

        return $stages;
    }

    /** The closed stages' keys. */
    public static function closed(Model $model): array
    {
        return array_keys(array_filter(self::of($model), fn ($stage) => $stage['closed']));
    }

    /** A stage's label, or the key when it's none of the model's. */
    public static function label(Model $model, ?string $key): string
    {
        return $key === null || $key === '' ? '—' : (self::of($model)[$key]['label'] ?? $key);
    }

    /** `{ key, label, closed }` for the UI. */
    public static function shape(Model $model, string $key): array
    {
        $stage = self::of($model)[$key] ?? null;

        return ['key' => $key, 'label' => $stage['label'] ?? $key, 'closed' => $stage['closed'] ?? false];
    }

    /**
     * The record's stage: `{ stage, label, closed, next, since, stale }`,
     * `next` what `$user` may move it to, `since` when it entered it (RFC
     * 0110; null when that isn't known) and `stale` whether that's longer
     * than the stage's `stale`.
     */
    public static function state(Model $model, $user): array
    {
        $field = $model->stageField();
        $now = (string) $model->getAttribute($field);
        $here = self::shape($model, $now);
        $since = self::since($model);

        return [
            'stage' => $now,
            'label' => $here['label'],
            'closed' => $here['closed'],
            'since' => $since,
            'stale' => self::isStale($model, $now, $since),
            'next' => self::next($model, $user),
        ];
    }

    /** Where `$user` may move the record now: each `{ key, label, closed }`. */
    public static function next(Model $model, $user): array
    {
        $now = (string) $model->getAttribute($model->stageField());

        return array_values(array_map(
            fn ($key) => self::shape($model, $key),
            array_filter(array_keys(self::of($model)), fn ($key) => self::whyNot($model, $now, $key, $user) === null),
        ));
    }

    /**
     * Why `$user` may not move `$model` from `$from` to `$to`: `[status,
     * message]`, or null when they may. Without a user (a console
     * command, a queue) only the ways and the approval are kept.
     */
    public static function whyNot(Model $model, ?string $from, string $to, $user): ?array
    {
        $stages = self::of($model);
        if (! isset($stages[$to])) {
            return [422, __(':stage isn\'t a stage of this.', ['stage' => $to])];
        }
        $words = ['from' => self::label($model, $from), 'to' => $stages[$to]['label']];
        if ($from === $to) {
            return [422, __('It\'s :to already.', $words)];
        }
        $next = isset($stages[$from]) ? $stages[$from]['next'] : null;
        if ($next !== null && ! in_array($to, $next, true)) {
            return [422, __(':from can\'t go to :to.', $words)];
        }
        if ($stages[$to]['approved'] && ! (method_exists($model, 'isApproved') && $model->isApproved())) {
            return [422, __('Not approved yet: :to needs an approval.', $words)];
        }
        if ($user) {
            $response = Gate::forUser($user)->inspect($stages[$to]['ability'] ?? 'update', $model);
            if ($response->denied()) {
                return [403, $response->message() ?: __('You may not move it to :to.', $words)];
            }
        }

        return null;
    }

    /** Before a new record is written: an empty stage is the first one; another, refused. */
    public static function creating(Model $model): void
    {
        $field = $model->stageField();
        $stages = array_keys(self::of($model));
        if ($stages === []) {
            return;
        }
        $stage = $model->getAttribute($field);
        if ($stage === null || $stage === '') {
            $model->setAttribute($field, $stages[0]);

            return;
        }
        if (self::$forced === 0 && (string) $stage !== $stages[0]) {
            throw ValidationException::withMessages([$field => __('A new one starts as :first.', ['first' => self::label($model, $stages[0])])]);
        }
    }

    /** After a new record is written: its first stage, kept (RFC 0110). */
    public static function created(Model $model): void
    {
        $stage = $model->getAttribute($model->stageField());
        if ($stage !== null && $stage !== '') {
            self::keep($model, null, (string) $stage);
        }
    }

    /** Before a change is written: a move the rules don't allow is refused. */
    public static function updating(Model $model): void
    {
        $field = $model->stageField();
        if (self::$forced > 0 || ! $model->isDirty($field)) {
            return;
        }
        $from = $model->getOriginal($field);
        $why = self::whyNot($model, $from === null ? null : (string) $from, (string) $model->getAttribute($field), auth()->user());
        if ($why === null) {
            return;
        }
        if ($why[0] === 403) {
            abort(403, $why[1]);
        }
        throw ValidationException::withMessages([$field => $why[1]]);
    }

    /** After a move: `StageMoved`, and the person assigned told when someone else moved it. */
    public static function updated(Model $model): void
    {
        $field = $model->stageField();
        if (! $model->wasChanged($field)) {
            return;
        }
        $from = $model->getOriginal($field);
        $from = $from === null ? null : (string) $from;
        $to = (string) $model->getAttribute($field);
        $by = auth()->user();
        self::keep($model, $from, $to);
        event(new StageMoved($model, $from, $to, $by));
        self::tellAssigned($model, $from, $to, $by);
    }

    /** The notice's title and body: *Ada moved customer Acme to Solved*, *In progress → Solved*. */
    public static function said(Model $model, ?string $from, string $to, $by): array
    {
        return [
            __(':name moved :one :title to :stage', [
                'name' => $by ? (string) ($by->name ?? $by->email ?? __('Someone')) : __('The app'),
                'one' => method_exists($model, 'watchedName') ? $model->watchedName() : Str::lower(Str::snake(class_basename($model), ' ')),
                'title' => self::titleOf($model),
                'stage' => self::label($model, $to),
            ]),
            self::label($model, $from).' → '.self::label($model, $to),
        ];
    }

    /** `$query` narrowed to the records not in a closed stage (a model without stages, as it is). */
    public static function open(Builder $query): Builder
    {
        $model = $query->getModel();
        if (! self::has($model)) {
            return $query;
        }
        $closed = self::closed($model);
        $column = $model->qualifyColumn($model->stageField());

        return $closed === [] ? $query : $query->where(fn ($q) => $q->whereNotIn($column, $closed)->orWhereNull($column));
    }

    /**
     * `$query` narrowed to the records in any of `$states` (RFC 0107's list
     * filter): a stage's key, `_open` (not closed) or `_closed`, which a
     * key can't be. Unknown ones
     * narrow nothing.
     */
    public static function filter(Builder $query, string $column, array $states): void
    {
        $model = $query->getModel();
        if (! self::has($model)) {
            return;
        }
        $stages = self::of($model);
        $states = array_values(array_filter($states, fn ($s) => is_string($s) && ($s === '_open' || $s === '_closed' || isset($stages[$s]))));
        if ($states === []) {
            return;
        }
        $closed = self::closed($model);
        $keys = [];
        foreach ($states as $state) {
            $keys = array_merge($keys, match ($state) {
                '_open' => array_values(array_diff(array_keys($stages), $closed)),
                '_closed' => $closed,
                default => [$state],
            });
        }
        $keys = array_values(array_unique($keys));
        $open = in_array('_open', $states, true);
        $query->where(function ($q) use ($column, $keys, $open) {
            $q->whereIn($column, $keys ?: ['']);
            // A row with no stage yet is the first's, open.
            if ($open) {
                $q->orWhereNull($column);
            }
        });
    }

    /** How many of `$class`'s records are in each stage, for `$user` (`viewAny`). */
    public static function counts(string $class): array
    {
        $model = new $class;
        $field = $model->stageField();
        $counts = array_fill_keys(array_keys(self::of($model)), 0);
        foreach ($class::query()->toBase()->selectRaw($model->getQuery()->getGrammar()->wrap($field).' as stage, count(*) as n')->groupBy($field)->get() as $row) {
            $key = (string) ($row->stage ?? array_key_first($counts));
            $counts[$key] = ($counts[$key] ?? 0) + (int) $row->n;
        }

        return $counts;
    }

    /** Whether the moves are kept: `ElyraBackend::stages()`'s table is there. */
    public static function keeps(): bool
    {
        return self::$keeps ??= Schema::hasTable(self::MOVES);
    }

    /** `$model`'s moves, in order: each `{ from, to, at, by }`. */
    public static function moves(Model $model): array
    {
        if (! self::keeps()) {
            return [];
        }

        return DB::table(self::MOVES)->where('model', $model->getTable())->where('record', (string) $model->getKey())
            ->orderBy('at')->orderBy('id')->get()
            ->map(fn ($m) => ['from' => $m->from, 'to' => $m->to, 'at' => (int) $m->at, 'by' => $m->by_id === null ? null : ['id' => $m->by_id, 'name' => $m->by_name]])
            ->all();
    }

    /** When `$model` entered its stage (RFC 0110), or null when that isn't known. */
    public static function since(Model $model): ?int
    {
        return self::sinceMany($model, [$model->getKey()], [(string) $model->getKey() => (string) $model->getAttribute($model->stageField())])[(string) $model->getKey()] ?? null;
    }

    /**
     * When each of `$keys` entered its stage, by key: its last move's, when
     * that's into the stage it's in now (`$stages`, key => stage); a record
     * whose moves weren't kept, or not all of them, has none.
     */
    public static function sinceMany(Model $model, array $keys, array $stages): array
    {
        if (! self::keeps() || $keys === []) {
            return [];
        }
        $last = [];
        foreach (array_chunk(array_map('strval', $keys), 500) as $chunk) {
            $rows = DB::table(self::MOVES)->where('model', $model->getTable())->whereIn('record', $chunk)
                ->orderBy('at')->orderBy('id')->get(['record', 'to', 'at']);
            foreach ($rows as $row) {
                $last[(string) $row->record] = $row;
            }
        }
        $since = [];
        foreach ($last as $key => $row) {
            if ((string) $row->to === (string) ($stages[$key] ?? '')) {
                $since[$key] = (int) $row->at;
            }
        }

        return $since;
    }

    /** Whether a record in `$stage` since `$since` has been there too long. */
    public static function isStale(Model $model, string $stage, ?int $since, ?int $now = null): bool
    {
        $after = self::of($model)[$stage]['stale'] ?? null;

        return $after !== null && $since !== null && ($now ?? time()) - $since >= $after;
    }

    /** The move kept (RFC 0110), when the table is there; it mustn't undo the write. */
    private static function keep(Model $model, ?string $from, string $to): void
    {
        if (! self::keeps()) {
            return;
        }
        $by = auth()->user();
        try {
            DB::table(self::MOVES)->insert([
                'model' => $model->getTable(),
                'record' => (string) $model->getKey(),
                'from' => $from,
                'to' => $to,
                'at' => time(),
                'by_id' => $by ? (string) $by->getAuthIdentifier() : null,
                'by_name' => $by ? (string) ($by->name ?? $by->email ?? '') : null,
            ]);
        } catch (\Throwable $e) {
            report($e);
        }
    }

    /** The person assigned, when someone else moved it and they don't watch it (the watchers are told already). */
    private static function tellAssigned(Model $model, ?string $from, string $to, $by): void
    {
        if (! method_exists($model, 'assigneeFields')) {
            return;
        }
        $byId = $by ? (string) $by->getAuthIdentifier() : null;
        $watchers = class_exists(\Elyra\Backend\Watchers\Watchers::class) && \Elyra\Backend\Watchers\Watchers::watches($model)
            ? \Illuminate\Support\Facades\DB::table(\Elyra\Backend\Watchers\Watchers::TABLE)
                ->where('model', $model->getTable())->where('record', (string) $model->getKey())
                ->pluck('user_id')->map(fn ($id) => (string) $id)->all()
            : [];
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        [$title, $body] = self::said($model, $from, $to, $by);
        foreach (array_unique(array_filter(array_map(fn ($f) => (string) $model->getAttribute($f), $model->assigneeFields()))) as $id) {
            if ($id === $byId || in_array($id, $watchers, true) || ! ($user = $users::find($id))) {
                continue;
            }
            if (! Gate::forUser($user)->allows('view', $model)) {
                continue;
            }
            try {
                $user->notify(new RecordChanged($title, $body, '/'.self::resourceOf($model).'/'.$model->getKey(), [
                    'action' => 'stage', 'model' => self::resourceOf($model), 'record' => (string) $model->getKey(),
                    'from' => $from, 'to' => $to,
                ]));
            } catch (\Throwable $e) {
                // A notice that can't be sent mustn't undo the move.
                report($e);
            }
        }
    }

    private static function resourceOf(Model $model): string
    {
        return self::$resources[get_class($model)] ?? $model->getTable();
    }

    private static function titleOf(Model $model): string
    {
        foreach (['watchedTitle', 'assignedTitle', 'commentTitle'] as $method) {
            if (method_exists($model, $method)) {
                return $model->{$method}();
            }
        }

        return '#'.$model->getKey();
    }
}
