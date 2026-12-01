<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Approvals\Approvals;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * A record's approval (RFC 0097), for the models `Route::elyraApprovals()`
 * names: read through the model's `view` policy, asked through its
 * `update` policy, decided by the person asked, withdrawn by the one who
 * asked.
 */
class ApprovalsController
{
    /** GET /{resource}/{id}/approval: `{ approval, can }`. */
    public static function show(Request $request, string $model, string $id): array
    {
        return Approvals::state(self::record($model, $id), $request->user());
    }

    /** POST /{resource}/{id}/approval: `{ person, note }`, or `{ people, note }` in order (RFC 0101). */
    public static function ask(Request $request, string $model, string $id): array
    {
        $request->validate([
            'person' => ['required_without:people', 'nullable', 'string', 'max:100'],
            'people' => ['required_without:person', 'nullable', 'array', 'max:10'],
            'people.*' => ['string', 'max:100'],
            'note' => ['nullable', 'string', 'max:2000'],
        ]);
        $record = self::record($model, $id);
        Gate::authorize('update', $record);
        $people = $request->input('people') ?: (string) $request->input('person');
        Approvals::ask($record, $request->user(), $people, $request->input('note'));

        return Approvals::state($record, $request->user());
    }

    /** POST /{resource}/{id}/approval/approve or /decline (`{ reason }`). */
    public static function decide(Request $request, string $model, string $id, bool $approve): array
    {
        $request->validate(['reason' => ['nullable', 'string', 'max:2000']]);
        $record = self::record($model, $id);
        Approvals::decide($record, $request->user(), $approve, $request->input('reason'));

        return Approvals::state($record, $request->user());
    }

    /**
     * POST /{resource}/approvals/approve or /decline (`{ ids, reason }`,
     * RFC 0100): each that waits for the user decided, the rest skipped.
     */
    public static function decideMany(Request $request, string $model, bool $approve): array
    {
        $request->validate([
            'ids' => ['required', 'array', 'min:1', 'max:'.Approvals::MAX_MANY],
            'ids.*' => ['required'],
            'reason' => ['nullable', 'string', 'max:2000'],
        ]);

        return Approvals::decideMany($model, (array) $request->input('ids'), $request->user(), $approve, $request->input('reason'));
    }

    /** DELETE /{resource}/{id}/approval: withdrawn by the one who asked. */
    public static function withdraw(Request $request, string $model, string $id): array
    {
        $record = self::record($model, $id);
        Approvals::withdraw($record, $request->user());

        return Approvals::state($record, $request->user());
    }

    /** The record, after its `view` policy. */
    private static function record(string $model, string $id): Model
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        return $record;
    }
}
