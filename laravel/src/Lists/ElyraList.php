<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Due\Due;
use Elyra\Backend\Stages\Stages;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;
use Illuminate\Support\Carbon;

/**
 * A desktop list's question, answered (RFC 0071): the search, the filters,
 * the sort and the page an Elyra `Table` sends, each through what the
 * controller allows, and the totals over every row that matched.
 *
 *   Invoice::query()->elyraList($request, [
 *       'search' => ['number', 'customer'],
 *       'sort' => ['number', 'due', 'amount'],
 *       'filters' => ['status' => 'options', 'amount' => 'range', 'due' => 'dates', 'customer' => 'text'],
 *       'totals' => ['amount' => 'sum'],
 *       'groups' => ['customer', 'status'],
 *       'trashed' => true, // a SoftDeletes model's trash (RFC 0088)
 *       'board' => 'stage', // `board=1`: each stage's page and count (RFC 0108); `times=1`: its times in stage (RFC 0110)
 *   ]);
 *
 * A key, a sort or a kind the options don't name is ignored; every value is
 * bound, never written into the SQL. A `group` from `groups` (RFC 0074)
 * orders the page by it first and answers each group on the page with its
 * count and totals over every row that matched. A filter of kind
 * `approval` (RFC 0098), on a model with `ElyraApprovals`, takes `mine`,
 * `waiting`, `approved`, `declined` and `none`, and answers each row's
 * current approval in `approvals`, by the row's key. One of kind `due`
 * (RFC 0106) takes `overdue`, `today`, `week` and `none`, by the column as
 * a day (or, cast so, a moment) in the app's timezone. One of kind
 * `stage` (RFC 0107), on a model with `ElyraStages`, takes its stages'
 * keys, `_open` (not closed) and `_closed`.
 */
class ElyraList
{
    private const KINDS = ['text', 'options', 'range', 'dates', 'approval', 'due', 'stage'];

    private const TOTALS = ['sum', 'avg', 'min', 'max', 'count'];

    public static function apply(Builder $query, Request $request, array $options = []): ElyraPaginator|ElyraBoard|ElyraStageTimes
    {
        $options += ['search' => [], 'sort' => [], 'filters' => [], 'totals' => [], 'groups' => [], 'per_page' => 25, 'max_per_page' => 100, 'trashed' => false, 'board' => null];

        // The trash (RFC 0088): with `'trashed' => true`, a list of a model
        // with SoftDeletes answers `trashed=only` (the deleted) and `with`.
        if ($options['trashed'] && method_exists($query->getModel(), 'bootSoftDeletes')) {
            match ($request->query('trashed')) {
                'only' => $query->onlyTrashed(),
                'with' => $query->withTrashed(),
                default => null,
            };
        }
        $wrap = fn (string $column) => $query->getQuery()->getGrammar()->wrap($column);

        // The search: any of the columns contains the term, ignoring case.
        $term = trim((string) $request->query('search', ''));
        if ($term !== '' && $options['search']) {
            $query->where(function (Builder $q) use ($options, $term, $wrap) {
                foreach ($options['search'] as $column) {
                    $q->orWhereRaw('lower('.$wrap($column).") like lower(?) escape '!'", [self::contains($term)]);
                }
            });
        }

        // The filters, each as its kind says. An `approval` one, on a model
        // with `ElyraApprovals`, also puts each row's approval beside the
        // page (RFC 0098).
        $approvals = in_array('approval', $options['filters'], true) && method_exists($query->getModel(), 'scopeApprovalState');
        $sent = $request->query('filters', []);
        if (is_array($sent)) {
            foreach ($options['filters'] as $column => $kind) {
                if (! in_array($kind, self::KINDS, true) || ! array_key_exists($column, $sent)) {
                    continue;
                }
                if ($kind === 'approval') {
                    // The record's current approval (RFC 0098), not a column.
                    if ($approvals) {
                        Approvals::filter($query, is_array($sent[$column]) ? $sent[$column] : [$sent[$column]], $request->user() ? (string) $request->user()->getAuthIdentifier() : null);
                    }

                    continue;
                }
                if ($kind === 'stage') {
                    // A record's stage (RFC 0107): its keys, `_open` or `_closed`.
                    Stages::filter($query, $column, is_array($sent[$column]) ? $sent[$column] : [$sent[$column]]);

                    continue;
                }
                if ($kind === 'due') {
                    // Due by (RFC 0106): overdue, today, within a week, no date.
                    Due::filter($query, $column, is_array($sent[$column]) ? $sent[$column] : [$sent[$column]]);

                    continue;
                }
                self::filter($query, $column, $kind, $sent[$column], $wrap);
            }
        }

        // The board (RFC 0108): each stage's first page and count, by the
        // same search and filters, when the options allow it and it's asked.
        if ($options['board'] && $request->boolean('board')) {
            return ElyraBoard::answer($query, $request, $options);
        }
        // Its times in stage (RFC 0110), by the same search and filters.
        if ($options['board'] && $request->boolean('times')) {
            return ElyraStageTimes::answer($query, $request, $options);
        }

        // The totals: over every row that matched, before the sort and the page.
        $totals = null;
        $asked = array_filter($options['totals'], fn ($fn) => in_array($fn, self::TOTALS, true));
        // A group the controller allows (RFC 0074), and the rows it's counted over.
        $group = $request->query('group');
        $group = is_string($group) && in_array($group, $options['groups'], true) ? $group : null;
        $filtered = $group ? clone $query : null;
        if ($asked) {
            $select = [];
            foreach ($asked as $column => $fn) {
                $select[] = "{$fn}(".$wrap($column).') as '.$wrap("elyra_total_{$column}");
            }
            $row = (clone $query)->toBase()->reorder()->selectRaw(implode(', ', $select))->first();
            $totals = [];
            foreach ($asked as $column => $fn) {
                $value = $row?->{"elyra_total_{$column}"};
                // Over no rows a sum and a count are 0; a mean, a least and a greatest aren't.
                if ($value !== null) {
                    $totals[$column] = (float) $value;
                } elseif ($fn === 'sum' || $fn === 'count') {
                    $totals[$column] = 0.0;
                }
            }
        }

        // Grouped, the group first, so its rows are together across pages.
        if ($group) {
            $query->orderBy($group);
        }

        // The sort: a column the controller allows, else the key; then the key.
        $key = $query->getModel()->getKeyName();
        $sort = $request->query('sort');
        $column = is_string($sort) && in_array($sort, $options['sort'], true) ? $sort : $key;
        $query->orderBy($column, $request->query('direction') === 'desc' ? 'desc' : 'asc');
        if ($column !== $key) {
            $query->orderBy($key);
        }

        $perPage = max(1, min((int) $request->query('per_page', $options['per_page']), $options['max_per_page']));
        $page = $query->paginate($perPage);

        $groups = $group ? self::groups($filtered, $page->items(), $group, $asked, $wrap) : null;
        $states = $approvals
            ? Approvals::onRows($query->getModel()->getTable(), array_map(fn ($item) => $item->getKey(), $page->items()))
            : null;

        return new ElyraPaginator($page->items(), $page->total(), $page->perPage(), $page->currentPage(), $page->getOptions(), $totals, $groups, $states);
    }

    /**
     * The groups on the page, each with its count and totals over every row
     * that matched: keyed by the value as the desktop has it in the row's
     * JSON (text as it is, `""` for none), counted by the column's own.
     */
    private static function groups(Builder $filtered, array $items, string $column, array $asked, callable $wrap): array
    {
        $raws = [];
        foreach ($items as $item) {
            $key = self::keyOf($item->toArray()[$column] ?? null);
            $raw = $item->getRawOriginal($column);
            $raws[$key] ??= [];
            if (! in_array($raw, $raws[$key], true)) {
                $raws[$key][] = $raw;
            }
        }
        if (! $raws) {
            return [];
        }
        $values = array_merge(...array_values($raws));
        $known = array_values(array_filter($values, fn ($v) => $v !== null));
        $none = in_array(null, $values, true);
        $select = [$wrap($column).' as '.$wrap('elyra_group'), 'count(*) as '.$wrap('elyra_count')];
        foreach ($asked as $c => $fn) {
            $select[] = "{$fn}(".$wrap($c).') as '.$wrap("elyra_total_{$c}");
        }
        $rows = (clone $filtered)->toBase()->reorder()
            ->where(function ($q) use ($column, $known, $none) {
                if ($known) {
                    $q->whereIn($column, $known);
                }
                if ($none) {
                    $q->orWhereNull($column);
                }
            })
            ->selectRaw(implode(', ', $select))
            ->groupBy($column)
            ->get();

        $byRaw = [];
        foreach ($raws as $key => $list) {
            foreach ($list as $raw) {
                $byRaw[$raw === null ? "\0" : (string) $raw] = $key;
            }
        }
        $out = [];
        foreach ($rows as $row) {
            $key = $byRaw[$row->elyra_group === null ? "\0" : (string) $row->elyra_group] ?? null;
            if ($key === null) {
                continue;
            }
            $n = (int) $row->elyra_count;
            $was = $out[$key] ?? ['count' => 0, 'totals' => $asked ? [] : null];
            foreach ($asked as $c => $fn) {
                $v = $row->{"elyra_total_{$c}"};
                $before = $was['totals'][$c] ?? null;
                $was['totals'][$c] = match ($fn) {
                    'sum', 'count' => ($before ?? 0.0) + (float) ($v ?? 0),
                    'min' => $v === null ? $before : min($before ?? (float) $v, (float) $v),
                    'max' => $v === null ? $before : max($before ?? (float) $v, (float) $v),
                    // A mean of two runs (none and empty text): weighted by their counts.
                    'avg' => $v === null ? $before : ($before === null ? (float) $v : ($before * $was['count'] + (float) $v * $n) / ($was['count'] + $n)),
                };
                if ($was['totals'][$c] === null) {
                    unset($was['totals'][$c]);
                }
            }
            $was['count'] += $n;
            $out[$key] = $was;
        }

        return $out;
    }

    /** A group's key: its JSON value as text, `""` for none; a whole float as an integer, as JavaScript writes it. */
    private static function keyOf(mixed $value): string
    {
        return match (true) {
            $value === null => '',
            is_bool($value) => $value ? 'true' : 'false',
            is_float($value) && floor($value) === $value && abs($value) < 1e15 => (string) (int) $value,
            is_scalar($value) => (string) $value,
            default => json_encode($value),
        };
    }

    /** `%term%`, its `%`, `_` and `!` as themselves (`escape '!'`). */
    private static function contains(string $term): string
    {
        return '%'.str_replace(['!', '%', '_'], ['!!', '!%', '!_'], $term).'%';
    }

    private static function filter(Builder $query, string $column, string $kind, mixed $value, callable $wrap): void
    {
        switch ($kind) {
            case 'text':
                if (is_string($value) && trim($value) !== '') {
                    $query->whereRaw('lower('.$wrap($column).") like lower(?) escape '!'", [self::contains(trim($value))]);
                }
                break;
            case 'options':
                $values = is_array($value) ? $value : (is_scalar($value) ? [$value] : []);
                if ($values && array_is_list($values) && count(array_filter($values, 'is_scalar')) === count($values)) {
                    $query->whereIn($column, $values);
                }
                break;
            case 'range':
                if (! is_array($value) || array_is_list($value)) {
                    break;
                }
                if (isset($value['min']) && is_numeric($value['min'])) {
                    $query->where($column, '>=', $value['min'] + 0);
                }
                if (isset($value['max']) && is_numeric($value['max'])) {
                    $query->where($column, '<=', $value['max'] + 0);
                }
                break;
            case 'dates':
                if (! is_array($value) || array_is_list($value)) {
                    break;
                }
                if (self::isDay($value['from'] ?? null)) {
                    $query->where($column, '>=', $value['from']);
                }
                if (self::isDay($value['to'] ?? null)) {
                    // Before the next day: a time on the last day is in.
                    $query->where($column, '<', Carbon::parse($value['to'])->addDay()->toDateString());
                }
                break;
        }
    }

    private static function isDay(mixed $value): bool
    {
        if (! is_string($value) || ! preg_match('/^(\d{4})-(\d{2})-(\d{2})$/', $value, $m)) {
            return false;
        }

        return checkdate((int) $m[2], (int) $m[3], (int) $m[1]);
    }
}
