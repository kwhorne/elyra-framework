<?php

namespace Elyra\Backend\Approvals;

use Elyra\Backend\Away\Away;
use Elyra\Backend\History\History;
use Elyra\Backend\Notifications\ApprovalAsked;
use Elyra\Backend\Notifications\ApprovalDecided;
use Elyra\Backend\Teams\Teams;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Query\Builder as QueryBuilder;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;

/**
 * Approvals (RFC 0097), in `elyra_approvals`: a record asked of a person,
 * approved or declined by them, withdrawn by the one who asked, and asked
 * again when an approved record changes. Each step is told and kept as a
 * history line.
 */
final class Approvals
{
    /** The table the approvals are kept in (the package's migration). */
    public const TABLE = 'elyra_approvals';

    /** The fields a change to never undoes an approval. */
    private const BOOKKEEPING = ['created_at', 'updated_at', 'deleted_at'];

    /** Each model's resource name, as `Route::elyraApprovals()` names it: for a notice's link. */
    private static array $resources = [];

    public static function resource(string $class, string $resource): void
    {
        self::$resources[$class] = trim($resource, '/');
    }

    /**
     * The record's current approval, or null. In steps (RFC 0101), `done`
     * is the steps before this one that were approved: `{ id, name, at }`.
     */
    public static function current(Model $model): ?array
    {
        $row = self::of($model)->orderByDesc('id')->first();
        if (! $row) {
            return null;
        }
        $approval = self::shape($row);
        $approval['done'] = $approval['steps'] > 1
            ? self::of($model)->where('chain', $approval['chain'])->where('state', 'approved')
                ->where('step', '<', $approval['step'])
                ->orderBy('step')->get()
                ->map(fn ($r) => [
                    'id' => (string) ($r->decided_by ?? $r->asked_of),
                    'name' => (string) ($r->decided_by_name ?? $r->asked_of_name),
                    'at' => (int) $r->decided_at,
                ])->all()
            : [];
        // The person asked is away (RFC 0105): until when, and who decides in their place.
        $of = $approval['asked_of']['id'];
        if ($approval['state'] === 'waiting' && ! str_starts_with($of, 'team:') && ($away = Away::of($of))) {
            $approval['asked_of']['away'] = ['until' => $away['until'], 'stand_in' => $away['stand_in']];
        }

        return $approval;
    }

    /** The states a list filters by (RFC 0098): `mine` is waiting, asked of the user; `none` never asked or withdrawn. */
    public const STATES = ['mine', 'waiting', 'approved', 'declined', 'none'];

    /** The current approval of each of `$table`'s records: the latest row each. */
    public static function currentRows(string $table): QueryBuilder
    {
        $latest = DB::table(self::TABLE)->where('model', $table)->groupBy('record')->selectRaw('MAX(id)');

        return DB::table(self::TABLE)->whereIn('id', $latest);
    }

    /**
     * `$query` narrowed to the records whose current approval is any of
     * `$states` (RFC 0098), `mine` for `$userId`. Unknown states are
     * ignored; none known, nothing is narrowed.
     */
    public static function filter(Builder $query, array $states, ?string $userId): void
    {
        $states = array_values(array_intersect(self::STATES, array_filter($states, 'is_string')));
        if ($states === []) {
            return;
        }
        $model = $query->getModel();
        $table = $model->getTable();
        $key = $model->qualifyColumn($model->getKeyName());
        $query->where(function (Builder $where) use ($states, $userId, $table, $key) {
            $plain = array_values(array_intersect($states, ['waiting', 'approved', 'declined']));
            if ($plain) {
                $where->orWhereIn($key, self::currentRows($table)->whereIn('state', $plain)->select('record'));
            }
            if (in_array('mine', $states, true)) {
                if ($userId === null) {
                    $where->orWhereRaw('1 = 0');
                } else {
                    $where->orWhereIn($key, self::currentRows($table)->where('state', 'waiting')
                        ->whereIn('asked_of', self::askedOfKeys($userId))->where('asked_by', '!=', $userId)->select('record'));
                }
            }
            if (in_array('none', $states, true)) {
                $where->orWhereNotIn($key, self::currentRows($table)->whereIn('state', ['waiting', 'approved', 'declined'])->select('record'));
            }
        });
    }

    /**
     * The current approval of each of `$keys` (RFC 0098), in one query:
     * `{ state, asked_of, asked_of_name }` by the record's key as text; a
     * record never asked, or withdrawn, isn't in it.
     */
    public static function onRows(string $table, array $keys): array
    {
        if ($keys === []) {
            return [];
        }
        $keys = array_map('strval', $keys);
        $latest = DB::table(self::TABLE)->where('model', $table)->whereIn('record', $keys)->groupBy('record')->selectRaw('MAX(id)');
        $out = [];
        foreach (DB::table(self::TABLE)->whereIn('id', $latest)->where('state', '!=', 'withdrawn')->get() as $row) {
            $out[(string) $row->record] = [
                'state' => $row->state,
                'asked_of' => (string) $row->asked_of,
                'asked_of_name' => $row->asked_of_name,
                'step' => (int) ($row->step ?? 1),
                'steps' => (int) ($row->steps ?? 1),
            ];
        }

        return $out;
    }

    /** `{ approval, can: { ask, approve, decline, withdraw } }` for `$user`. */
    public static function state(Model $model, $user): array
    {
        $approval = self::current($model);
        $me = $user ? (string) $user->getAuthIdentifier() : null;
        $waiting = ($approval['state'] ?? null) === 'waiting';

        return [
            'approval' => $approval,
            'can' => [
                'ask' => $user !== null && Gate::forUser($user)->allows('update', $model),
                'approve' => $waiting && $me !== null && self::whyNot($approval, $me, $user) === null,
                'decline' => $waiting && $me !== null && self::whyNot($approval, $me, $user) === null,
                'withdraw' => $waiting && $approval['asked_by']['id'] === $me,
            ],
        ];
    }

    /**
     * `$user` asks `$people` (one id, or several in order) to approve
     * `$model`, with `$note`; the model's `approvalSteps()` come after
     * (RFC 0101), without the one who asked or anyone twice. The first is
     * asked now, each next when the one before approves. A waiting one is
     * replaced.
     */
    public static function ask(Model $model, $user, string|array $people, ?string $note): array
    {
        $me = (string) $user->getAuthIdentifier();
        $picked = array_values(array_unique(array_filter(array_map('strval', (array) $people), fn ($p) => $p !== '')));
        if ($picked === []) {
            throw ValidationException::withMessages(['person' => [__('Say who approves it.')]]);
        }
        if (in_array($me, $picked, true)) {
            throw ValidationException::withMessages(['person' => [__('Ask someone else to approve it.')]]);
        }
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $persons = [];
        foreach ($picked as $id) {
            $persons[$id] = $users::find($id) ?? throw ValidationException::withMessages(['person' => [__('No such person.')]]);
        }
        foreach (method_exists($model, 'approvalSteps') ? (array) $model->approvalSteps() : [] as $step) {
            // A team (RFC 0102): any one of it decides the step.
            if (Teams::is($step)) {
                $persons['team:'.$step->getKey()] ??= $step;

                continue;
            }
            $id = is_object($step) ? (string) $step->getAuthIdentifier() : (string) $step;
            if ($id === '' || $id === $me || isset($persons[$id])) {
                continue;
            }
            if ($person = is_object($step) ? $step : $users::find($id)) {
                $persons[$id] = $person;
            }
        }
        $current = self::current($model);
        if (($current['state'] ?? null) === 'waiting') {
            self::of($model)->where('id', $current['id'])->update(['state' => 'withdrawn', 'decided_at' => time()]);
        }
        $note = trim((string) $note);
        $chain = array_map(fn ($id, $p) => ['id' => (string) $id, 'name' => Teams::is($p) ? Teams::nameOf($p) : self::nameOf($p)], array_keys($persons), $persons);
        $id = self::insertStep($model, ['id' => $me, 'name' => self::nameOf($user)], $chain, 1, $note === '' ? null : $note, null);
        $first = reset($persons);
        $firstId = (string) array_key_first($persons);
        History::note(
            $model,
            'asked',
            ['approver' => [null, $firstId]] + ($note === '' ? [] : ['note' => [null, $note]]),
            array_column($chain, 'name', 'id'),
        );
        self::tellAsked($model, $first, __(':name asks you to approve :one :title', [
            'name' => self::nameOf($user), 'one' => self::word($model), 'title' => self::titleOf($model),
        ]), $note);

        return self::shape(DB::table(self::TABLE)->find($id));
    }

    /**
     * Step `$step` of `$chain` (everyone, `{ id, name }`, in order) asked,
     * for `$by`; the request's id is `$request`, or this row's for the
     * first step. The row's id.
     */
    private static function insertStep(Model $model, array $by, array $chain, int $step, ?string $note, ?int $request): int
    {
        $person = $chain[$step - 1];
        $id = DB::table(self::TABLE)->insertGetId([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'asked_by' => $by['id'],
            'asked_by_name' => $by['name'],
            'asked_of' => $person['id'],
            'asked_of_name' => $person['name'],
            'note' => $note,
            'state' => 'waiting',
            'at' => time(),
            'chain' => $request,
            'step' => $step,
            'steps' => count($chain),
            'people' => json_encode($chain),
        ]);
        if ($request === null) {
            DB::table(self::TABLE)->where('id', $id)->update(['chain' => $id]);
        }

        return $id;
    }

    /** `$user`, the person asked, approves or declines (`$reason`) the waiting approval. */
    public static function decide(Model $model, $user, bool $approve, ?string $reason = null): array
    {
        $current = self::current($model);
        $me = (string) $user->getAuthIdentifier();
        match (self::whyNot($current, $me, $user)) {
            'not-waiting' => abort(409, __('Nothing waits for approval.')),
            'not-asked' => abort(403, __('Only the person asked may approve it.')),
            'own' => abort(403, __('Nobody approves their own request.')),
            default => null,
        };
        $reason = self::reasonFor($approve, $reason);
        $for = self::decidedFor($current, $me);
        $next = self::apply($model, $current, $approve, $reason, $user);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $asker = $users::find($current['asked_by']['id']);
        if ($asker && $next !== null) {
            // A step of several (RFC 0101): approved, and whom it waits for now.
            self::send($asker, $model, new ApprovalDecided(
                __(':name approved :one :title, now waiting for :next', [
                    'name' => self::byName($user, $for), 'one' => self::word($model), 'title' => self::titleOf($model), 'next' => $next['name'],
                ]),
                '',
                self::urlOf($model),
                ['model' => self::resourceOf($model), 'record' => (string) $model->getKey(), 'state' => 'waiting'],
            ));
        } elseif ($asker) {
            self::tellDecided($asker, $user, [$model], $approve, $reason, $for);
        }

        return self::current($model);
    }

    /** The most records one call decides (RFC 0100). */
    public const MAX_MANY = 500;

    /**
     * `$user` approves, or declines with `$reason`, each of `$class`'s
     * records `$ids` that waits for them (RFC 0100), each as `decide()`
     * would; the rest are skipped, with why: `missing`, `hidden` (its
     * `view` policy), `not-waiting`, `not-asked` or `own`. Each person who
     * asked is told once: of the one, or of how many.
     * `{ decided: [ids], skipped: [{ id, why }] }`.
     */
    public static function decideMany(string $class, array $ids, $user, bool $approve, ?string $reason = null): array
    {
        $reason = self::reasonFor($approve, $reason);
        $ids = array_values(array_unique(array_map('strval', $ids)));
        if (count($ids) > self::MAX_MANY) {
            throw ValidationException::withMessages(['ids' => [__('At most :max at a time.', ['max' => self::MAX_MANY])]]);
        }
        $me = (string) $user->getAuthIdentifier();
        $gate = Gate::forUser($user);
        $records = $class::query()->whereKey($ids)->get()->keyBy(fn ($r) => (string) $r->getKey());
        $decided = [];
        $skipped = [];
        $byAsker = [];
        $forAsker = [];
        foreach ($ids as $id) {
            $record = $records[$id] ?? null;
            $why = match (true) {
                $record === null => 'missing',
                ! $gate->allows('view', $record) => 'hidden',
                default => null,
            };
            if ($why === null) {
                $current = self::current($record);
                $why = self::whyNot($current, $me, $user);
            }
            if ($why !== null) {
                $skipped[] = ['id' => $id, 'why' => $why];

                continue;
            }
            DB::transaction(fn () => self::apply($record, $current, $approve, $reason, $user));
            $decided[] = $id;
            $byAsker[$current['asked_by']['id']][] = $record;
            $forAsker[$current['asked_by']['id']][] = self::decidedFor($current, $me);
        }
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        foreach ($byAsker as $askerId => $theirs) {
            if ($asker = $users::find($askerId)) {
                self::tellDecided($asker, $user, $theirs, $approve, $reason, count($theirs) === 1 ? $forAsker[$askerId][0] : null);
            }
        }

        return ['decided' => $decided, 'skipped' => $skipped];
    }

    /**
     * Why `$me` (`$user`) can't decide the approval `$current` now, or null:
     * it's asked of them, of a team they're in (RFC 0102), or of someone
     * away they stand in for (RFC 0105), and they didn't ask for it.
     */
    private static function whyNot(?array $current, string $me, $user = null): ?string
    {
        $of = $current['asked_of']['id'] ?? '';
        $asked = $of === $me
            || (str_starts_with($of, 'team:') ? Teams::isMember($user, substr($of, 5)) : ($of !== '' && Away::standsInFor($me, $of)));

        return match (true) {
            ($current['state'] ?? null) !== 'waiting' => 'not-waiting',
            ! $asked => 'not-asked',
            $current['asked_by']['id'] === $me => 'own',
            default => null,
        };
    }

    /**
     * What an approval asked of `$userId` has as `asked_of`: them, a team
     * of theirs (`team:3`), or someone away they stand in for (RFC 0105).
     */
    public static function askedOfKeys(string $userId): array
    {
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $user = $users::find($userId);

        return [
            $userId,
            ...array_map(fn ($id) => 'team:'.$id, Teams::idsOf($user)),
            ...array_column(Away::standingInFor($userId), 'id'),
        ];
    }

    /** How many approvals wait for `$userId` themselves, across the models (RFC 0105). */
    public static function countWaitingFor(string $userId): int
    {
        $latest = DB::table(self::TABLE)->groupBy('model', 'record')->selectRaw('MAX(id)');

        return DB::table(self::TABLE)->whereIn('id', $latest)->where('state', 'waiting')
            ->where('asked_of', $userId)->where('asked_by', '!=', $userId)->count();
    }

    /** `{ id, name }` of the person away `$me` decides `$current` for (RFC 0105), or null. */
    private static function decidedFor(array $current, string $me): ?array
    {
        $of = $current['asked_of'];

        return $of['id'] === $me || str_starts_with($of['id'], 'team:') ? null : ['id' => $of['id'], 'name' => $of['name']];
    }

    /** "Bob", or "Bob (for Linus)" when Bob stood in (RFC 0105). */
    private static function byName($user, ?array $for): string
    {
        return $for === null ? self::nameOf($user) : __(':name (for :for)', ['name' => self::nameOf($user), 'for' => $for['name']]);
    }

    /** A decline's reason, required; none for an approval. */
    private static function reasonFor(bool $approve, ?string $reason): string
    {
        $reason = trim((string) $reason);
        if (! $approve && $reason === '') {
            throw ValidationException::withMessages(['reason' => [__('Say why it is declined.')]]);
        }

        return $approve ? '' : $reason;
    }

    /**
     * The waiting approval `$current` decided, and its history line. An
     * approval of a step before the last (RFC 0101) asks the next person,
     * who's told: `{ id, name }` of them, or null when it's decided.
     */
    private static function apply(Model $model, array $current, bool $approve, string $reason, $user): ?array
    {
        self::of($model)->where('id', $current['id'])->update([
            'state' => $approve ? 'approved' : 'declined',
            'reason' => $approve ? null : $reason,
            'decided_at' => time(),
            // Who did: the person asked, or one of the team asked (RFC 0102).
            'decided_by' => (string) $user->getAuthIdentifier(),
            'decided_by_name' => self::nameOf($user),
        ] + (($for = self::decidedFor($current, (string) $user->getAuthIdentifier()))
            // For whom (RFC 0105): the person away the stand-in decided for.
            ? ['decided_for' => $for['id'], 'decided_for_name' => $for['name']]
            : []));
        $steps = $current['steps'] > 1 ? ['step' => [null, $current['step'].'/'.$current['steps']]] : [];
        $forLine = $for ? ['for' => [null, $for['id']]] : [];
        History::note(
            $model,
            $approve ? 'approved' : 'declined',
            ($approve ? [] : ['reason' => [null, $reason]]) + $steps + $forLine,
            $for ? [$for['id'] => $for['name']] : [],
        );
        if (! $approve || $current['step'] >= $current['steps']) {
            return null;
        }
        $next = $current['people'][$current['step']];
        self::insertStep($model, $current['asked_by'], $current['people'], $current['step'] + 1, $current['note'], $current['chain']);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        // A team's step (RFC 0102) isn't told to each of it: the inbox shows it.
        if (! str_starts_with($next['id'], 'team:') && ($person = $users::find($next['id']))) {
            self::tellAsked($model, $person, __(':name asks you to approve :one :title', [
                'name' => $current['asked_by']['name'], 'one' => self::word($model), 'title' => self::titleOf($model),
            ]), (string) $current['note']);
        }

        return $next;
    }

    /**
     * Tell `$asker` that `$user` decided `$records`: the one by its title,
     * many by how many; `$for` the person away they decided the one for.
     */
    private static function tellDecided($asker, $user, array $records, bool $approve, string $reason, ?array $for = null): void
    {
        $first = $records[0];
        $state = $approve ? 'approved' : 'declined';
        if (count($records) === 1) {
            $words = ['name' => self::byName($user, $for), 'one' => self::word($first), 'title' => self::titleOf($first)];
            self::send($asker, $first, new ApprovalDecided(
                $approve ? __(':name approved :one :title', $words) : __(':name declined :one :title', $words),
                $reason,
                self::urlOf($first),
                ['model' => self::resourceOf($first), 'record' => (string) $first->getKey(), 'state' => $state],
            ));

            return;
        }
        $words = ['name' => self::nameOf($user), 'count' => count($records), 'many' => Str::plural(self::word($first))];
        self::send($asker, $first, new ApprovalDecided(
            $approve ? __(':name approved :count :many', $words) : __(':name declined :count :many', $words),
            $reason,
            '/'.self::resourceOf($first),
            ['model' => self::resourceOf($first), 'records' => array_map(fn ($r) => (string) $r->getKey(), $records), 'state' => $state],
        ));
    }

    /** `$user`, who asked, withdraws the waiting approval. */
    public static function withdraw(Model $model, $user): void
    {
        $current = self::current($model);
        abort_unless(($current['state'] ?? null) === 'waiting', 409, __('Nothing waits for approval.'));
        abort_unless($current['asked_by']['id'] === (string) $user->getAuthIdentifier(), 403, __('Only the one who asked may withdraw it.'));
        self::of($model)->where('id', $current['id'])->update(['state' => 'withdrawn', 'decided_at' => time()]);
        History::note($model, 'withdrawn', [], []);
    }

    /**
     * After an update: an approved record changed in its approval fields is
     * asked again; in steps (RFC 0101), from the first, and one part way
     * through (a step approved, a later one waiting) too.
     */
    public static function changed(Model $model): void
    {
        $current = self::current($model);
        $state = $current['state'] ?? null;
        $partWay = $state === 'waiting' && $current['step'] > 1;
        if ($state !== 'approved' && ! $partWay) {
            return;
        }
        $fields = method_exists($model, 'approvalFields') ? $model->approvalFields() : null;
        // RFC 0107: a move from one stage to the next is bookkeeping too.
        $stage = method_exists($model, 'stageField') ? [$model->stageField()] : [];
        $changed = array_diff(array_keys($model->getChanges()), self::BOOKKEEPING, $stage);
        if ($fields !== null) {
            $changed = array_intersect($changed, $fields);
        }
        if ($changed === []) {
            return;
        }
        if ($partWay) {
            self::of($model)->where('id', $current['id'])->update(['state' => 'withdrawn', 'decided_at' => time()]);
        }
        $first = $current['people'][0];
        self::insertStep($model, $current['asked_by'], $current['people'], 1, $current['note'], null);
        History::note($model, 'reopened', ['approver' => [null, $first['id']]], [$first['id'] => $first['name']]);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $person = $users::find($first['id']);
        if ($person && (string) $person->getAuthIdentifier() !== (string) auth()->id()) {
            self::tellAsked($model, $person, __(':one :title was changed after you approved it', [
                'one' => ucfirst(self::word($model)), 'title' => self::titleOf($model),
            ]), '');
        }
    }

    private static function tellAsked(Model $model, $person, string $title, string $body): void
    {
        if (! Gate::forUser($person)->allows('view', $model)) {
            return;
        }
        self::send($person, $model, new ApprovalAsked($title, $body, self::urlOf($model), [
            'model' => self::resourceOf($model), 'record' => (string) $model->getKey(), 'state' => 'waiting',
        ]));
        // With RFC 0094's watchers, the person asked watches it.
        if (class_exists(\Elyra\Backend\Watchers\Watchers::class) && \Elyra\Backend\Watchers\Watchers::watches($model)) {
            \Elyra\Backend\Watchers\Watchers::watch($model, (string) $person->getAuthIdentifier());
        }
        // Away (RFC 0105): the stand-in is told too, for them.
        $id = (string) $person->getAuthIdentifier();
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        if (($away = Away::of($id)) && ($standIn = $users::find($away['stand_in']['id'])) && Gate::forUser($standIn)->allows('view', $model)) {
            self::send($standIn, $model, new ApprovalAsked(
                __('For :name, who is away: :title', ['name' => self::nameOf($person), 'title' => $title]),
                $body,
                self::urlOf($model),
                ['model' => self::resourceOf($model), 'record' => (string) $model->getKey(), 'state' => 'waiting', 'for' => $id],
            ));
        }
    }

    private static function send($user, Model $model, $notice): void
    {
        try {
            // A notice that can't be sent mustn't undo the write.
            $user->notify($notice);
        } catch (\Throwable $e) {
            report($e);
        }
    }

    private static function of(Model $model)
    {
        return DB::table(self::TABLE)->where('model', $model->getTable())->where('record', (string) $model->getKey());
    }

    private static function resourceOf(Model $model): string
    {
        return self::$resources[get_class($model)] ?? $model->getTable();
    }

    private static function urlOf(Model $model): string
    {
        return '/'.self::resourceOf($model).'/'.$model->getKey();
    }

    private static function word(Model $model): string
    {
        return method_exists($model, 'approvalName') ? $model->approvalName() : $model->getTable();
    }

    private static function titleOf(Model $model): string
    {
        return method_exists($model, 'approvalTitle') ? $model->approvalTitle() : '#'.$model->getKey();
    }

    private static function nameOf($user): string
    {
        return (string) ($user->name ?? $user->email ?? $user->getAuthIdentifier());
    }

    private static function shape(object $row): array
    {
        return [
            'id' => (int) $row->id,
            'state' => $row->state,
            'asked_by' => ['id' => (string) $row->asked_by, 'name' => (string) $row->asked_by_name],
            'asked_of' => ['id' => (string) $row->asked_of, 'name' => (string) $row->asked_of_name],
            'note' => $row->note,
            'reason' => $row->reason,
            'at' => (int) $row->at,
            'decided_at' => $row->decided_at === null ? null : (int) $row->decided_at,
            // Who decided it (RFC 0102): the person asked, or one of the team.
            'decided_by' => isset($row->decided_by) && $row->decided_by !== null
                ? ['id' => (string) $row->decided_by, 'name' => (string) $row->decided_by_name]
                : null,
            // For whom (RFC 0105): the person away, when their stand-in decided it.
            'decided_for' => isset($row->decided_for) && $row->decided_for !== null
                ? ['id' => (string) $row->decided_for, 'name' => (string) $row->decided_for_name]
                : null,
            // In steps (RFC 0101); a row from before them is a request of one.
            'chain' => (int) ($row->chain ?? $row->id),
            'step' => (int) ($row->step ?? 1),
            'steps' => (int) ($row->steps ?? 1),
            'people' => isset($row->people) && $row->people !== null
                ? json_decode($row->people, true)
                : [['id' => (string) $row->asked_of, 'name' => (string) $row->asked_of_name]],
        ];
    }
}
