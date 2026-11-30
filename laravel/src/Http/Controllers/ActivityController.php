<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\History\History;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * The app's activity (RFC 0090): every record's history in one place, for
 * the models `Route::elyraActivity([...])` names, each only for a user its
 * policy's `viewAny` lets list them. A line's `model` is its resource's
 * name, as the route names it.
 */
class ActivityController
{
    /** GET /elyra/activity: the lines, newest first, 25 a page, a batch as one. */
    public static function index(Request $request, array $models): array
    {
        $request->validate([
            'models' => ['sometimes', 'array'],
            'models.*' => ['string'],
            'user' => ['sometimes', 'nullable', 'string'],
            'actions' => ['sometimes', 'array'],
            'actions.*' => ['in:created,updated,deleted,restored'],
            'since' => ['sometimes', 'nullable', 'integer'],
            'until' => ['sometimes', 'nullable', 'integer'],
            'before' => ['sometimes', 'nullable', 'integer'],
        ]);
        $tables = self::tables($models, $request->input('models'));
        $before = $request->input('before');

        return self::named(History::activity([
            'models' => array_keys($tables),
            'user' => $request->input('user'),
            'actions' => $request->input('actions', []),
            'since' => $request->input('since'),
            'until' => $request->input('until'),
        ], $before === null ? null : (int) $before), $tables);
    }

    /** GET /elyra/activity/batches/{batch}: a batch's lines, in order; `after` a line's id. */
    public static function batch(Request $request, array $models, string $batch): array
    {
        $request->validate(['after' => ['sometimes', 'nullable', 'integer']]);
        $tables = self::tables($models, null);
        $after = $request->input('after');

        return self::named(History::batchLines($batch, array_keys($tables), $after === null ? null : (int) $after), $tables);
    }

    /** GET /elyra/activity/users: who wrote the lines the user may see. */
    public static function users(Request $request, array $models): array
    {
        return History::users(array_keys(self::tables($models, null)));
    }

    /**
     * The tables of the models the user may list, by table, each to its
     * resource's name; only those `$asked` names, when given.
     */
    private static function tables(array $models, ?array $asked): array
    {
        $tables = [];
        foreach ($models as $resource => $class) {
            if ($asked !== null && ! in_array($resource, $asked, true)) {
                continue;
            }
            if (Gate::allows('viewAny', $class)) {
                $tables[(new $class)->getTable()] = $resource;
            }
        }

        return $tables;
    }

    /** Each line's `model` as its resource's name. */
    private static function named(array $lines, array $tables): array
    {
        return array_map(fn ($line) => ['model' => $tables[$line['model']] ?? $line['model']] + $line, $lines);
    }
}
