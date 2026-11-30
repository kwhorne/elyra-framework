<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\History\History;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Validator;

/**
 * A desktop's restore of many deleted rows, answered (RFC 0088): the `POST`
 * an Elyra `Table`'s trash sends, `{ ids }`, for a model with SoftDeletes.
 *
 *   return Invoice::query()->elyraRestoreMany($request);
 *
 * Each row is found among the trashed through the query and checked against
 * its policy (`ability`, `restore` by default); the ones that pass are
 * restored in one transaction, each with `restore()`, so its events work.
 * The answer: `{ restored, failed: { id: message } }`.
 */
class ElyraRestoreMany
{
    public static function apply(Builder $query, Request $request, array $options = []): array
    {
        $options += ['ability' => 'restore', 'max' => 500];

        Validator::make($request->only('ids'), [
            'ids' => ['required', 'array', 'min:1', 'max:'.$options['max']],
        ])->validate();
        $ids = array_values(array_unique(array_map('strval', $request->input('ids'))));

        $user = $request->user();
        $models = (clone $query)->onlyTrashed()->whereKey($ids)->get()->keyBy(fn ($model) => (string) $model->getKey());
        $failed = [];
        $passing = [];
        foreach ($ids as $id) {
            $model = $models->get($id);
            if (! $model) {
                $failed[$id] = __('Not deleted.');
                continue;
            }
            if ($options['ability'] !== null) {
                $answer = Gate::forUser($user)->inspect($options['ability'], $model);
                if ($answer->denied()) {
                    $failed[$id] = $answer->message() ?: __('This action is unauthorized.');
                    continue;
                }
            }
            $passing[] = $model;
        }

        // Each row's history line under one batch (RFC 0089).
        $restored = History::batch(count($passing), fn () =>
            DB::transaction(function () use ($passing) {
                foreach ($passing as $model) {
                    $model->restore();
                }

                return count($passing);
            }));

        return ['restored' => $restored, 'failed' => (object) $failed];
    }
}
