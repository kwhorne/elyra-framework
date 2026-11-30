<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\History\History;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Validator;
use Illuminate\Validation\Rules\Unique;
use Illuminate\Validation\ValidationException;

/**
 * A desktop's set of many rows, answered (RFC 0086): the `PATCH` an Elyra
 * `Table` sends for "Set Status for 340 rows" (RFC 0084), `{ ids, values }`,
 * through what the controller allows.
 *
 *   return Invoice::query()->elyraUpdateMany($request, [
 *       'rules' => (new UpdateInvoiceRequest)->rules(),
 *       'columns' => ['status', 'due', 'reminded'],
 *   ]);
 *
 * Only the fields given are validated, with their rules; a field that isn't
 * in `columns`, or a `unique` one for more than one row, is a 422. Each row
 * is found through the query (its scopes apply) and checked against its
 * policy (`ability`, `update` by default), and the rows that pass are saved
 * in one transaction. The answer: `{ updated, failed: { id: message } }`.
 */
class ElyraUpdateMany
{
    public static function apply(Builder $query, Request $request, array $options = []): array
    {
        $options += ['rules' => [], 'columns' => [], 'ability' => 'update', 'max' => 500, 'quietly' => false];

        // The request: a list of keys, at most `max`, and the values.
        Validator::make($request->only('ids', 'values'), [
            'ids' => ['required', 'array', 'min:1', 'max:'.$options['max']],
            'values' => ['required', 'array'],
        ])->validate();
        $ids = array_values(array_unique(array_map('strval', $request->input('ids'))));
        $values = $request->input('values');

        // Only the columns the controller allows: anything else is the user's
        // value refused, not dropped.
        $refused = array_diff(array_keys($values), $options['columns']);
        if ($refused) {
            throw ValidationException::withMessages(
                array_fill_keys($refused, [__("This field can't be set for many rows.")])
            );
        }

        // The given fields' own rules; one that's unique can't be for many.
        $rules = array_intersect_key($options['rules'], $values);
        if (count($ids) > 1) {
            foreach ($rules as $field => $rule) {
                if (self::unique($rule)) {
                    throw ValidationException::withMessages([
                        $field => [__("This field can't be the same for many rows.")],
                    ]);
                }
            }
        }
        Validator::make($values, $rules)->validate();

        // The rows, through the query, and each one's policy.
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

        // The ones that pass, in one transaction: each saved, its events,
        // casts and `updated_at` as a single update has them; or `quietly`,
        // one statement.
        // Each row's history line under one batch (RFC 0089).
        $updated = History::batch(count($passing), fn () =>
            DB::transaction(function () use ($query, $passing, $values, $options) {
                if ($passing === []) {
                    return 0;
                }
                if ($options['quietly']) {
                    return (clone $query)->whereKey(array_map(fn ($m) => $m->getKey(), $passing))->update($values);
                }
                foreach ($passing as $model) {
                    // The columns are the controller's allowlist, so not `$fillable`'s.
                    $model->forceFill($values)->save();
                }

                return count($passing);
            }));

        return ['updated' => $updated, 'failed' => (object) $failed];
    }

    /** Whether a field's rules have `unique`. */
    private static function unique(mixed $rule): bool
    {
        foreach (is_array($rule) ? $rule : explode('|', (string) $rule) as $part) {
            if ($part instanceof Unique || (is_string($part) && str_starts_with($part, 'unique'))) {
                return true;
            }
        }

        return false;
    }
}
