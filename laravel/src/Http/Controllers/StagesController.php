<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Stages\Stages;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;
use Illuminate\Validation\ValidationException;

/**
 * A record's stage (RFC 0107): the model's stages and how many are in
 * each, a record's stage and where the user may move it, and the move.
 */
class StagesController
{
    /** GET /elyra/stages/{resource}: `{ stages: [{ key, label, closed }], counts }`, through `viewAny`. */
    public static function index(Request $request, string $model): array
    {
        Gate::authorize('viewAny', $model);
        $record = new $model;

        return [
            'stages' => array_map(fn ($key) => Stages::shape($record, $key), array_keys(Stages::of($record))),
            'counts' => Stages::counts($model),
        ];
    }

    /** GET /{resource}/{id}/stage: `{ stage, label, closed, next }`, through `view`. */
    public static function show(Request $request, string $model, string $id): array
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        return Stages::state($record, $request->user());
    }

    /**
     * POST /{resource}/{id}/stage `{ to }`: moved, when the stage's ways,
     * its ability and its approval allow it; 422 with why, or 403. The
     * record's stage after.
     */
    public static function move(Request $request, string $model, string $id): array
    {
        $request->validate(['to' => ['required', 'string', 'max:100']]);
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);
        $field = $record->stageField();
        $from = $record->getAttribute($field);
        $why = Stages::whyNot($record, $from === null ? null : (string) $from, (string) $request->input('to'), $request->user());
        if ($why !== null) {
            abort_if($why[0] === 403, 403, $why[1]);

            throw ValidationException::withMessages(['to' => $why[1]]);
        }
        $record->setAttribute($field, (string) $request->input('to'));
        $record->save();

        return Stages::state($record->fresh(), $request->user());
    }
}
