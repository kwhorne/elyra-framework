<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\Stages\Stages;
use Illuminate\Contracts\Support\Arrayable;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;

/**
 * A list as a board (RFC 0108): with `'board' => 'stage'` in `elyraList`'s
 * options and `board=1` in the question, each of the model's stages
 * (`ElyraStages`, RFC 0107) with its count and its first page, by the
 * list's search and filters, in one answer:
 *
 *     { stages: [{ key, label, closed, count, data: [...] }] }
 *
 * An open stage's page is `per_stage` (25) in the list's sort, else due
 * first (RFC 0106) then newest; a closed one's its latest
 * `closed_per_stage` (5). Each card has `stage_next`, the stages the user
 * may move it to now, and `stage_since` and `stale` (RFC 0110): since
 * when it's in its stage (null when that isn't known), and whether
 * that's longer than the stage's `stale`. `stage=open&page=2` is one
 * column's next page.
 */
final class ElyraBoard implements Arrayable, \JsonSerializable
{
    private function __construct(private array $stages) {}

    /** `$query`, searched and filtered as the list is, as a board. */
    public static function answer(Builder $query, Request $request, array $options): self
    {
        $model = $query->getModel();
        abort_unless(Stages::has($model), 422, __('This list has no stages to make a board of.'));
        $field = $model->stageField();
        $column = $model->qualifyColumn($field);
        $user = $request->user();
        $perStage = max(1, min((int) $request->query('per_stage', $options['per_stage'] ?? 25), $options['max_per_page'] ?? 100));
        $closedPerStage = max(0, (int) ($options['closed_per_stage'] ?? 5));
        $only = $request->query('stage');
        $page = max(1, (int) $request->query('page', 1));
        $stages = Stages::of($model);
        $first = array_key_first($stages);

        $answer = [];
        foreach ($stages as $key => $stage) {
            if (is_string($only) && $only !== $key) {
                continue;
            }
            $of = (clone $query)->where(function ($q) use ($column, $key, $first) {
                $q->where($column, $key);
                // A row with no stage yet is the first's.
                if ($key === $first) {
                    $q->orWhereNull($column);
                }
            });
            $count = (clone $of)->toBase()->getCountForPagination();
            $take = $stage['closed'] ? ($only === $key ? $perStage : $closedPerStage) : $perStage;
            self::order($of, $request, $options, $stage['closed']);
            $rows = $take > 0 ? $of->forPage($page, $take)->get() : collect();
            $since = Stages::sinceMany($model, $rows->modelKeys(), $rows->mapWithKeys(fn ($r) => [(string) $r->getKey() => $key])->all());
            $answer[] = [
                'key' => $key,
                'label' => $stage['label'],
                'closed' => $stage['closed'],
                'count' => $count,
                'page' => $page,
                'data' => $rows->map(function ($record) use ($user, $since, $key, $model) {
                    $next = Stages::next($record, $user);
                    $row = $record->toArray();
                    $row['stage_next'] = array_map(fn ($s) => $s['key'], $next);
                    $row['stage_since'] = $since[(string) $record->getKey()] ?? null;
                    $row['stale'] = Stages::isStale($model, $key, $row['stage_since']);

                    return $row;
                })->values()->all(),
            ];
        }

        return new self($answer);
    }

    /**
     * A column's order: the list's sort when it asks for an allowed one
     * other than the key;
     * else a closed stage's latest first, an open one's due first (soonest,
     * the undated after) then newest.
     */
    private static function order(Builder $query, Request $request, array $options, bool $closed): void
    {
        $model = $query->getModel();
        $key = $model->getKeyName();
        $sort = $request->query('sort');
        // The key is a list's default sort, not a column's order: it's left out.
        if (is_string($sort) && $sort !== $key && in_array($sort, $options['sort'] ?? [], true)) {
            $query->orderBy($sort, $request->query('direction') === 'desc' ? 'desc' : 'asc')->orderBy($key);

            return;
        }
        if ($closed) {
            $query->orderByDesc($model->usesTimestamps() ? $model->getUpdatedAtColumn() : $key)->orderByDesc($key);

            return;
        }
        $due = method_exists($model, 'dueField') ? $model->dueField() : null;
        if ($due) {
            $wrapped = $query->getQuery()->getGrammar()->wrap($model->qualifyColumn($due));
            $query->orderByRaw("case when {$wrapped} is null or {$wrapped} = '' then 1 else 0 end")->orderBy($due);
        }
        $query->orderByDesc($key);
    }

    public function toArray(): array
    {
        return ['stages' => $this->stages];
    }

    public function jsonSerialize(): array
    {
        return $this->toArray();
    }
}
