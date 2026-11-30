<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\History\History;
use Illuminate\Database\Eloquent\SoftDeletes;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * GET /{resource}/{id}/history (RFC 0089): a record's history, newest first,
 * 25 a page, `?before=` a line's id for the next. Only for a user its
 * model's `view` policy lets see the record; a deleted one's too.
 */
class HistoryController
{
    public static function answer(Request $request, string $model, string $id): array
    {
        $request->validate(['before' => ['nullable', 'integer']]);
        $query = $model::query();
        if (in_array(SoftDeletes::class, class_uses_recursive($model), true)) {
            $query->withTrashed();
        }
        $record = $query->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        $before = $request->input('before');

        return History::lines($record->getTable(), (string) $record->getKey(), $before === null ? null : (int) $before);
    }

    /**
     * POST /{resource}/{id}/history/{line}/put-back (RFC 0091), `{ fields }`:
     * the line's fields back to their values from before, after the
     * record's `update` policy.
     */
    public static function putBack(Request $request, string $model, string $id, string $line): array
    {
        $request->validate(['fields' => ['sometimes', 'array'], 'fields.*' => ['string']]);
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('update', $record);

        return History::putBack($record, (int) $line, $request->input('fields', []));
    }

    /**
     * POST /{resource}/history/batches/{batch}/put-back (RFC 0091): each of
     * the batch's rows back, each row's `update` policy asked.
     */
    public static function putBackBatch(Request $request, string $model, string $batch): array
    {
        return History::putBackBatch($model::query(), $batch, $request->user());
    }
}
