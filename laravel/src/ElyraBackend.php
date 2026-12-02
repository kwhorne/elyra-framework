<?php

namespace Elyra\Backend;

/**
 * The package itself. A path repository installed with `@dev` has no other
 * way to say which release it is (RFC 0057): `php artisan elyra:contract`
 * reports it, `php artisan about` shows it, and `rata check --backend`
 * holds it against the desktop app's.
 */
final class ElyraBackend
{
    /** The Elyra release this package is from, bumped with the rest at a release. */
    public const VERSION = '0.71.0';

    /**
     * Keep a list's saved views on the server (RFC 0076): its table's
     * migration, for `php artisan migrate`. Call it in a service provider's
     * `boot`, with `Route::elyraViews()` in routes/api.php.
     */
    public static function views(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations');
    }

    /**
     * Keep a record's history (RFC 0089): the `elyra_history` table's
     * migration, for `php artisan migrate`. Call it in a service provider's
     * `boot`, with `use ElyraHistory;` on the models and
     * `Route::elyraHistory([...])` in routes/api.php.
     */
    public static function history(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/history');
    }

    /**
     * Keep comments on records (RFC 0092): the `elyra_comments` table's
     * migration, for `php artisan migrate`. With `use ElyraComments;` on the
     * models and `Route::elyraComments([...])` in routes/api.php.
     */
    public static function comments(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/comments');
    }

    /**
     * Time in stage (RFC 0110): the `elyra_stage_moves` table's migration,
     * for `php artisan migrate`. Each move of a model with `ElyraStages` is
     * kept from then on: since when a record is in its stage, a stage's
     * `stale`, and the list's times (`times=1`). `php artisan
     * elyra:stage-moves --from-history` fills in the records from before.
     * And `elyra:due` in the schedule, which tells whoever the model's
     * `escalateTo('stale')` names of a record in a stage with `escalate`
     * for too long (RFC 0111).
     */
    public static function stages(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/stages');
        // RFC 0111: a stage's `escalate` is told by `elyra:due`.
        self::scheduleDue();
    }

    /** `elyra:due` in the schedule every minute, once however many ask. */
    private static function scheduleDue(): void
    {
        // Once per application: a test's fresh app schedules it again.
        static $for = null;
        if ($for === spl_object_id(app())) {
            return;
        }
        $for = spl_object_id(app());
        $schedule = fn ($schedule) => $schedule->command('elyra:due')->everyMinute()->withoutOverlapping();
        $schedules = \Illuminate\Console\Scheduling\Schedule::class;
        app()->resolved($schedules) ? $schedule(app($schedules)) : app()->afterResolving($schedules, $schedule);
    }

    /**
     * Send records to someone to approve (RFC 0097): the `elyra_approvals`
     * table's migration, for `php artisan migrate`. With `use
     * ElyraApprovals;` on the models and `Route::elyraApprovals([...])` in
     * routes/api.php.
     */
    public static function approvals(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/approvals');
    }

    /**
     * Teams (RFC 0102): the app's own, `teams(Team::class, of: fn ($user)
     * => $user->teams, members: fn ($team) => $team->users)`; or, with no
     * model, the package's `elyra_teams` (its migration, for `php artisan
     * migrate`). With `$teamFields` on the models and
     * `Route::elyraTeams([...])` in routes/api.php.
     */
    public static function teams(?string $model = null, ?\Closure $of = null, ?\Closure $members = null): void
    {
        if ($model === null) {
            app('migrator')->path(__DIR__.'/../database/migrations/teams');
        }
        \Elyra\Backend\Teams\Teams::use($model, $of, $members);
    }

    /**
     * Away (RFC 0105): a user's period away and the stand-in who decides
     * their approvals meanwhile. The `elyra_away` table's migration, for
     * `php artisan migrate`, and `elyra:away` in the schedule every minute
     * (it tells a stand-in when a period starts). With
     * `Route::elyraAway()` in routes/api.php.
     */
    public static function away(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/away');
        \Elyra\Backend\Away\Away::enable();
        $schedule = fn ($schedule) => $schedule->command('elyra:away')->everyMinute()->withoutOverlapping();
        $schedules = \Illuminate\Console\Scheduling\Schedule::class;
        app()->resolved($schedules) ? $schedule(app($schedules)) : app()->afterResolving($schedules, $schedule);
    }

    /**
     * Due by (RFC 0106): the `elyra_due_told` table's migration, for `php
     * artisan migrate`, and `elyra:due` in the schedule every minute, which
     * tells the person assigned to each of `$models`' records (resource =>
     * class, each with `$dueField`) the morning before it's due and once
     * when it's overdue; and escalates (RFC 0109) what of theirs waited too
     * long, overdue or an approval, to whoever the model's `escalateTo()`
     * names (`elyra_escalations`).
     */
    public static function due(array $models): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/due');
        \Elyra\Backend\Due\Due::use($models);
        self::scheduleDue();
    }

    /**
     * Keep reminders on records (RFC 0095): the `elyra_reminders` table's
     * migration, for `php artisan migrate`, and `elyra:reminders` in the
     * schedule every minute (`php artisan schedule:work`, or the server's
     * cron). With `use ElyraReminders;` on the models and
     * `Route::elyraReminders([...])` in routes/api.php.
     */
    public static function reminders(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/reminders');
        $schedule = fn ($schedule) => $schedule->command('elyra:reminders')->everyMinute()->withoutOverlapping();
        $schedules = \Illuminate\Console\Scheduling\Schedule::class;
        app()->resolved($schedules) ? $schedule(app($schedules)) : app()->afterResolving($schedules, $schedule);
    }

    /**
     * Let users watch records (RFC 0094): the `elyra_watchers` table's
     * migration, for `php artisan migrate`. With `use ElyraWatchers;` on the
     * models and `Route::elyraWatchers([...])` in routes/api.php.
     */
    public static function watchers(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/watchers');
    }
}
