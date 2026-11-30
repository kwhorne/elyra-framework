<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\History\History;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Validator;

/**
 * A desktop's delete of many rows, answered (RFC 0087): the `DELETE` an Elyra
 * `Table`'s selection sends, `{ ids }`.
 *
 *   return Invoice::query()->elyraDestroyMany($request);
 *
 * Each row is found through the query (its scopes apply) and checked
 * against its policy (`ability`, `delete` by default); the ones that pass
 * are deleted in one transaction, each with `delete()`, so soft deletes,
 * events and observers work. The answer: `{ deleted, failed: { id: message } }`.
 */
class ElyraDestroyMany
{
    public static function apply(Builder $query, Request $request, array $options = []): array
    {
        $options += ['ability' => 'delete', 'max' => 500];

        Validator::make($request->only('ids'), [
            'ids' => ['required', 'array', 'min:1', 'max:'.$options['max']],
        ])->validate();
        $ids = array_values(array_unique(array_map('strval', $request->input('ids'))));

        $user = $request->user();
        $models = (clone $query)->whereKey($ids)->get()->keyBy(fn ($model) => (string) $model->getKey());
        $failed = [];
        $passing = [];
        foreach ($ids as $id) {
            $model = $models->get($id);
            if (! $model) {
                $failed[$id] = __('Not found.');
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
        $deleted = History::batch(count($passing), fn () =>
            DB::transaction(function () use ($passing) {
                foreach ($passing as $model) {
                    $model->delete();
                }

                return count($passing);
            }));

        return ['deleted' => $deleted, 'failed' => (object) $failed];
    }
}
