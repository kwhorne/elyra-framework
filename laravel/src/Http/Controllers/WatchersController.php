<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Watchers\Watchers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * Who watches a record (RFC 0094), for the models `Route::elyraWatchers()`
 * names: through the model's `view` policy, each user their own.
 */
class WatchersController
{
    /** GET /{resource}/{id}/watchers: `{ watching, count }`. */
    public static function show(Request $request, string $model, string $id): array
    {
        return Watchers::state(self::record($model, $id), $request->user());
    }

    /** PUT (watch) or DELETE (stop) /{resource}/{id}/watchers: `{ watching, count }`. */
    public static function update(Request $request, string $model, string $id, bool $on): array
    {
        $record = self::record($model, $id);
        $user = (string) $request->user()->getAuthIdentifier();
        $on ? Watchers::watch($record, $user) : Watchers::unwatch($record, $user);

        return Watchers::state($record, $request->user());
    }

    /** The record, after its `view` policy. */
    private static function record(string $model, string $id): Model
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        return $record;
    }
}
