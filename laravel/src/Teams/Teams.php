<?php

namespace Elyra\Backend\Teams;

use Closure;
use Illuminate\Database\Eloquent\Model;

/**
 * Teams (RFC 0102): the app's, read through `ElyraBackend::teams(Team::class,
 * of: fn ($user) => $user->teams, members: fn ($team) => $team->users)`, or
 * the package's own (`elyra_teams`) when it names no model. A team is
 * anything with a key and a name.
 */
final class Teams
{
    private static ?string $model = null;

    private static ?Closure $of = null;

    private static ?Closure $members = null;

    /** The app's teams: `$model`, the user's (`$of`), a team's people (`$members`). */
    public static function use(?string $model, ?Closure $of, ?Closure $members): void
    {
        self::$model = $model;
        self::$of = $of;
        self::$members = $members;
    }

    /** The team model: the app's, or the package's. */
    public static function model(): string
    {
        return self::$model ?? Team::class;
    }

    /** `$user`'s teams, `{ id, name }`. */
    public static function of($user): array
    {
        if ($user === null) {
            return [];
        }
        $teams = self::$of
            ? (self::$of)($user)
            : Team::query()->whereHas('users', fn ($q) => $q->where('elyra_team_user.user_id', (string) $user->getAuthIdentifier()))->get();

        return collect($teams)->map(fn ($t) => self::shape($t))->values()->all();
    }

    /** The keys of `$user`'s teams, as text. */
    public static function idsOf($user): array
    {
        return array_column(self::of($user), 'id');
    }

    /** Whether `$user` is in team `$id`. */
    public static function isMember($user, string $id): bool
    {
        return $user !== null && in_array($id, self::idsOf($user), true);
    }

    public static function find(string $id): ?Model
    {
        return self::model()::query()->whereKey($id)->first();
    }

    /** Team `$id`'s people. */
    public static function members(string $id): array
    {
        $team = self::find($id);
        if (! $team) {
            return [];
        }

        return collect(self::$members ? (self::$members)($team) : $team->users)->all();
    }

    /** `{ id, name }` of a team. */
    public static function shape($team): array
    {
        return ['id' => (string) $team->getKey(), 'name' => self::nameOf($team)];
    }

    public static function nameOf($team): string
    {
        return (string) ($team->name ?? $team->title ?? '#'.$team->getKey());
    }

    /** The names of teams `$ids`, by id. */
    public static function names(array $ids): array
    {
        $ids = array_values(array_unique(array_filter(array_map('strval', $ids), fn ($id) => $id !== '')));

        return $ids === [] ? [] : self::model()::query()->whereKey($ids)->get()
            ->mapWithKeys(fn ($t) => [(string) $t->getKey() => self::nameOf($t)])->all();
    }

    /** Whether `$value` is a team (an approval's step, RFC 0102). */
    public static function is($value): bool
    {
        return $value instanceof Model && is_a($value, self::model());
    }
}
