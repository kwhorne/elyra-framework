<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Reminders\Reminders;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * Reminders on records (RFC 0095): a record's through the model's `view`
 * policy, and the user's own, which no one else sees.
 */
class RemindersController
{
    /** GET /{resource}/{id}/reminders: the user's open ones on it, soonest first. */
    public static function index(Request $request, string $resource, string $model, string $id): array
    {
        $record = self::record($model, $id);

        return Reminders::ofRecord($resource, (string) $record->getKey(), $request->user());
    }

    /** POST /{resource}/{id}/reminders: `{ at, note }`. */
    public static function store(Request $request, string $resource, string $model, string $id): array
    {
        $request->validate([
            'at' => ['required', 'integer', 'min:1'],
            'note' => ['nullable', 'string', 'max:'.Reminders::MAX_NOTE],
        ]);

        return Reminders::set($resource, self::record($model, $id), (int) $request->input('at'), $request->input('note'), $request->user());
    }

    /** GET /elyra/reminders: the user's, open first; `?done=1` the done ones too. */
    public static function mine(Request $request): array
    {
        return Reminders::mine($request->user(), $request->boolean('done'));
    }

    /** PATCH /elyra/reminders/{id}: `{ at }` snoozes it, `{ done: true }` marks it done. */
    public static function update(Request $request, string $id): array
    {
        $request->validate([
            'at' => ['sometimes', 'integer', 'min:1'],
            'done' => ['sometimes', 'boolean'],
        ]);
        $own = self::own($request, $id);
        if ($request->has('at')) {
            Reminders::snooze($own['id'], (int) $request->input('at'));
        } elseif ($request->boolean('done')) {
            Reminders::done($own['id']);
        }

        return Reminders::own($own['id'], $request->user());
    }

    /** DELETE /elyra/reminders/{id}. */
    public static function destroy(Request $request, string $id)
    {
        Reminders::delete(self::own($request, $id)['id']);

        return response()->noContent();
    }

    private static function own(Request $request, string $id): array
    {
        $own = Reminders::own((int) $id, $request->user());
        abort_unless($own !== null, 404, __('Not found.'));

        return $own;
    }

    /** The record, after its `view` policy. */
    private static function record(string $model, string $id): Model
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        return $record;
    }
}
