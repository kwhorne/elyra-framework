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
    public const VERSION = '0.66.0';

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
     * Let users watch records (RFC 0094): the `elyra_watchers` table's
     * migration, for `php artisan migrate`. With `use ElyraWatchers;` on the
     * models and `Route::elyraWatchers([...])` in routes/api.php.
     */
    public static function watchers(): void
    {
        app('migrator')->path(__DIR__.'/../database/migrations/watchers');
    }
}
