<?php

namespace Elyra\Backend\Approvals;

use Elyra\Backend\History\History;
use Elyra\Backend\Notifications\ApprovalAsked;
use Elyra\Backend\Notifications\ApprovalDecided;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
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

    /** The record's current approval, or null. */
    public static function current(Model $model): ?array
    {
        $row = self::of($model)->orderByDesc('id')->first();

        return $row ? self::shape($row) : null;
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
                'approve' => $waiting && $approval['asked_of']['id'] === $me && $approval['asked_by']['id'] !== $me,
                'decline' => $waiting && $approval['asked_of']['id'] === $me && $approval['asked_by']['id'] !== $me,
                'withdraw' => $waiting && $approval['asked_by']['id'] === $me,
            ],
        ];
    }

    /** `$user` asks `$personId` to approve `$model`, with `$note`; a waiting one is replaced. */
    public static function ask(Model $model, $user, string $personId, ?string $note): array
    {
        $me = (string) $user->getAuthIdentifier();
        if ($personId === $me) {
            throw ValidationException::withMessages(['person' => [__('Ask someone else to approve it.')]]);
        }
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $person = $users::find($personId);
        if (! $person) {
            throw ValidationException::withMessages(['person' => [__('No such person.')]]);
        }
        $current = self::current($model);
        if (($current['state'] ?? null) === 'waiting') {
            self::of($model)->where('id', $current['id'])->update(['state' => 'withdrawn', 'decided_at' => time()]);
        }
        $note = trim((string) $note);
        $id = DB::table(self::TABLE)->insertGetId([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'asked_by' => $me,
            'asked_by_name' => self::nameOf($user),
            'asked_of' => $personId,
            'asked_of_name' => self::nameOf($person),
            'note' => $note === '' ? null : $note,
            'state' => 'waiting',
            'at' => time(),
        ]);
        History::note($model, 'asked', ['approver' => [null, $personId]] + ($note === '' ? [] : ['note' => [null, $note]]), [$personId => self::nameOf($person)]);
        self::tellAsked($model, $person, __(':name asks you to approve :one :title', [
            'name' => self::nameOf($user), 'one' => self::word($model), 'title' => self::titleOf($model),
        ]), $note);

        return self::shape(DB::table(self::TABLE)->find($id));
    }

    /** `$user`, the person asked, approves or declines (`$reason`) the waiting approval. */
    public static function decide(Model $model, $user, bool $approve, ?string $reason = null): array
    {
        $current = self::current($model);
        $me = (string) $user->getAuthIdentifier();
        abort_unless(($current['state'] ?? null) === 'waiting', 409, __('Nothing waits for approval.'));
        abort_unless($current['asked_of']['id'] === $me, 403, __('Only the person asked may approve it.'));
        abort_if($current['asked_by']['id'] === $me, 403, __('Nobody approves their own request.'));
        $reason = trim((string) $reason);
        if (! $approve && $reason === '') {
            throw ValidationException::withMessages(['reason' => [__('Say why it is declined.')]]);
        }
        self::of($model)->where('id', $current['id'])->update([
            'state' => $approve ? 'approved' : 'declined',
            'reason' => $approve ? null : $reason,
            'decided_at' => time(),
        ]);
        History::note($model, $approve ? 'approved' : 'declined', $approve ? [] : ['reason' => [null, $reason]], []);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $asker = $users::find($current['asked_by']['id']);
        if ($asker) {
            $words = ['name' => self::nameOf($user), 'one' => self::word($model), 'title' => self::titleOf($model)];
            self::send($asker, $model, new ApprovalDecided(
                $approve ? __(':name approved :one :title', $words) : __(':name declined :one :title', $words),
                $approve ? '' : $reason,
                self::urlOf($model),
                ['model' => self::resourceOf($model), 'record' => (string) $model->getKey(), 'state' => $approve ? 'approved' : 'declined'],
            ));
        }

        return self::current($model);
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

    /** After an update: an approved record changed in its approval fields is asked again. */
    public static function changed(Model $model): void
    {
        $current = self::current($model);
        if (($current['state'] ?? null) !== 'approved') {
            return;
        }
        $fields = method_exists($model, 'approvalFields') ? $model->approvalFields() : null;
        $changed = array_diff(array_keys($model->getChanges()), self::BOOKKEEPING);
        if ($fields !== null) {
            $changed = array_intersect($changed, $fields);
        }
        if ($changed === []) {
            return;
        }
        DB::table(self::TABLE)->insert([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'asked_by' => $current['asked_by']['id'],
            'asked_by_name' => $current['asked_by']['name'],
            'asked_of' => $current['asked_of']['id'],
            'asked_of_name' => $current['asked_of']['name'],
            'note' => $current['note'],
            'state' => 'waiting',
            'at' => time(),
        ]);
        History::note($model, 'reopened', ['approver' => [null, $current['asked_of']['id']]], [$current['asked_of']['id'] => $current['asked_of']['name']]);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $person = $users::find($current['asked_of']['id']);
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
        ];
    }
}
