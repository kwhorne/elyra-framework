<?php

namespace Elyra\Backend\Away;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Notifications\AwayStarted;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Validation\ValidationException;

/**
 * Away (RFC 0105), in `elyra_away`: a user's period away, from and until
 * (or until they say they're back), and the stand-in who decides their
 * approvals meanwhile. The approval stays asked of the person away; the
 * stand-in decides in their place. One level: a stand-in's own stand-in
 * isn't followed.
 */
final class Away
{
    /** The table the periods are kept in (the package's migration). */
    public const TABLE = 'elyra_away';

    private static bool $on = false;

    /** Turned on by `ElyraBackend::away()`; off, nobody is away. */
    public static function enable(): void
    {
        self::$on = true;
    }

    public static function enabled(): bool
    {
        return self::$on;
    }

    /** `$userId`'s period, now or to come: `{ from, until, stand_in, note, now }`, or null. */
    public static function period(string $userId, ?int $now = null): ?array
    {
        if (! self::$on) {
            return null;
        }
        $row = DB::table(self::TABLE)->where('user_id', $userId)->first();

        return $row && ! self::over($row, $now ?? time()) ? self::shape($row, $now ?? time()) : null;
    }

    /** `$userId`'s period when they're away now, or null. */
    public static function of(string $userId, ?int $now = null): ?array
    {
        $period = self::period($userId, $now);

        return $period && $period['now'] ? $period : null;
    }

    /** The periods of `$ids` who are away now, by id. */
    public static function ofMany(array $ids, ?int $now = null): array
    {
        $ids = array_values(array_unique(array_map('strval', $ids)));
        if (! self::$on || $ids === []) {
            return [];
        }
        $now ??= time();

        return self::now(DB::table(self::TABLE)->whereIn('user_id', $ids), $now)->get()
            ->mapWithKeys(fn ($row) => [(string) $row->user_id => self::shape($row, $now)])->all();
    }

    /** The people `$userId` stands in for now: `{ id, name, until }`. */
    public static function standingInFor(string $userId, ?int $now = null): array
    {
        if (! self::$on) {
            return [];
        }
        $now ??= time();

        return self::now(DB::table(self::TABLE)->where('stand_in', $userId), $now)->orderBy('user_name')->get()
            ->map(fn ($row) => ['id' => (string) $row->user_id, 'name' => (string) $row->user_name, 'until' => $row->ends_at === null ? null : (int) $row->ends_at])
            ->all();
    }

    /** Whether `$userId` stands in for `$for` now. */
    public static function standsInFor(string $userId, string $for, ?int $now = null): bool
    {
        return ($p = self::of($for, $now)) !== null && $p['stand_in']['id'] === $userId;
    }

    /**
     * `$user` is away from `$startsAt` to `$endsAt` (null: until they're
     * back), `$standIn` deciding in their place; the period before is
     * replaced. `$by` sets it: the user, or someone the `elyra.away-for`
     * gate lets (checked by the caller). Told at once when it starts now.
     */
    public static function set($user, string $standIn, int $startsAt, ?int $endsAt, ?string $note, $by = null): array
    {
        $me = (string) $user->getAuthIdentifier();
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        if ($standIn === $me) {
            throw ValidationException::withMessages(['stand_in' => [__('Someone else stands in for you.')]]);
        }
        $person = $users::find($standIn) ?? throw ValidationException::withMessages(['stand_in' => [__('No such person.')]]);
        if (! Gate::forUser($by ?? $user)->allows('elyra.people', $person)) {
            throw ValidationException::withMessages(['stand_in' => [__('No such person.')]]);
        }
        if ($endsAt !== null && $endsAt <= $startsAt) {
            throw ValidationException::withMessages(['ends_at' => [__('The end comes after the start.')]]);
        }
        // Two people standing in for each other, away at the same time, decide nothing.
        $theirs = DB::table(self::TABLE)->where('user_id', $standIn)->where('stand_in', $me)->first();
        if ($theirs && ($theirs->ends_at === null || $theirs->ends_at > $startsAt) && ($endsAt === null || $endsAt > $theirs->starts_at)) {
            throw ValidationException::withMessages(['stand_in' => [__(':name is away then, with you in their place.', ['name' => self::nameOf($person)])]]);
        }
        $note = trim((string) $note);
        DB::table(self::TABLE)->updateOrInsert(['user_id' => $me], [
            'user_name' => self::nameOf($user),
            'stand_in' => $standIn,
            'stand_in_name' => self::nameOf($person),
            'starts_at' => $startsAt,
            'ends_at' => $endsAt,
            'note' => $note === '' ? null : $note,
            'told_at' => null,
        ]);
        self::tellStarted();

        return self::period($me);
    }

    /** `$userId` is back: their period ends. */
    public static function back(string $userId): void
    {
        DB::table(self::TABLE)->where('user_id', $userId)->delete();
    }

    /**
     * Tell each stand-in whose period started and wasn't told, once, with
     * how many approvals already wait for the person away. How many were
     * told. `elyra:away` runs it; setting a period that starts now does too.
     */
    public static function tellStarted(?int $now = null): int
    {
        if (! self::$on) {
            return 0;
        }
        $now ??= time();
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $told = 0;
        foreach (self::now(DB::table(self::TABLE)->whereNull('told_at'), $now)->get() as $row) {
            DB::table(self::TABLE)->where('id', $row->id)->update(['told_at' => $now]);
            $standIn = $users::find($row->stand_in);
            if (! $standIn) {
                continue;
            }
            $waiting = Approvals::countWaitingFor((string) $row->user_id);
            $words = ['name' => (string) $row->user_name, 'count' => $waiting];
            $title = $row->ends_at === null
                ? __(':name is away: you decide for :name', $words)
                : __(':name is away until :date: you decide for :name', $words + ['date' => date('j F', (int) $row->ends_at - 1)]);
            try {
                // A notice that can't be sent mustn't stop the others.
                $standIn->notify(new AwayStarted(
                    $title,
                    $waiting === 0 ? '' : __(':count waiting', $words),
                    ['for' => (string) $row->user_id, 'until' => $row->ends_at === null ? null : (int) $row->ends_at, 'waiting' => $waiting],
                ));
                $told++;
            } catch (\Throwable $e) {
                report($e);
            }
        }

        return $told;
    }

    /** `$query` narrowed to the periods that hold at `$now`. */
    private static function now($query, int $now)
    {
        return $query->where('starts_at', '<=', $now)->where(fn ($q) => $q->whereNull('ends_at')->orWhere('ends_at', '>', $now));
    }

    private static function over(object $row, int $now): bool
    {
        return $row->ends_at !== null && (int) $row->ends_at <= $now;
    }

    private static function shape(object $row, int $now): array
    {
        return [
            'from' => (int) $row->starts_at,
            'until' => $row->ends_at === null ? null : (int) $row->ends_at,
            'stand_in' => ['id' => (string) $row->stand_in, 'name' => (string) $row->stand_in_name],
            'note' => $row->note,
            'now' => (int) $row->starts_at <= $now,
        ];
    }

    private static function nameOf($user): string
    {
        return (string) ($user->name ?? $user->email ?? $user->getAuthIdentifier());
    }
}
