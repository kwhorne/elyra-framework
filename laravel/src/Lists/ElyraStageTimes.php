<?php

namespace Elyra\Backend\Lists;

use Elyra\Backend\Stages\Stages;
use Illuminate\Contracts\Support\Arrayable;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;

/**
 * A list's times in stage (RFC 0110): with `'board' => 'stage'` in
 * `elyraList`'s options and `times=1` in the question, for the records
 * the list's search and filters keep and the period `from`..`to` (Unix
 * seconds; the last 30 days unless it says):
 *
 *     { stages: [{ key, label, closed, entered, left, median, p90, now, oldest }],
 *       cycle: { count, median, p90 }, from, to }
 *
 * A stay counts in the period it ends (`left`, `median`, `p90`, in
 * seconds); `entered` is how many began in it; `now` how many are in the
 * stage and `oldest` since when the longest of them. A record that went
 * back has a stay each time. The cycle is from a record's first stage to
 * the last time it entered a closed one, for the ones closed in the
 * period. Calendar time, computed when asked from `elyra_stage_moves`.
 */
final class ElyraStageTimes implements Arrayable, \JsonSerializable
{
    private function __construct(private array $times) {}

    /** `$query`, searched and filtered as the list is: its times in stage. */
    public static function answer(Builder $query, Request $request, array $options): self
    {
        $model = $query->getModel();
        abort_unless(Stages::has($model), 422, __('This list has no stages to time.'));
        abort_unless(Stages::keeps(), 422, __('The moves between stages aren\'t kept: ElyraBackend::stages().'));
        $to = $request->filled('to') ? (int) $request->query('to') : time();
        $from = $request->filled('from') ? (int) $request->query('from') : $to - 30 * 86400;
        $stages = Stages::of($model);
        $field = $model->stageField();
        $first = array_key_first($stages);

        // The records the list keeps, and the stage each is in.
        $current = (clone $query)->reorder()->toBase()
            ->select([$model->getQualifiedKeyName().' as k', $model->qualifyColumn($field).' as s'])
            ->get()->mapWithKeys(fn ($r) => [(string) $r->k => (string) ($r->s ?? $first)])->all();

        $stays = array_fill_keys(array_keys($stages), []);
        $entered = array_fill_keys(array_keys($stages), 0);
        $cycle = [];
        foreach (array_chunk(array_keys($current), 500, true) as $keys) {
            $moves = DB::table(Stages::MOVES)->where('model', $model->getTable())->whereIn('record', array_map('strval', $keys))
                ->where('at', '<=', $to)->orderBy('record')->orderBy('at')->orderBy('id')
                ->get(['record', 'from', 'to', 'at'])->groupBy('record');
            foreach ($moves as $record => $list) {
                $list = $list->values();
                $start = null;
                $closedAt = null;
                foreach ($list as $i => $move) {
                    $at = (int) $move->at;
                    $start ??= $move->from === null ? $at : null;
                    if (isset($entered[$move->to]) && $at >= $from) {
                        $entered[$move->to]++;
                    }
                    $next = $list[$i + 1] ?? null;
                    if ($next !== null && (int) $next->at >= $from && isset($stays[$move->to])) {
                        $stays[$move->to][] = (int) $next->at - $at;
                    }
                    if (($stages[$move->to]['closed'] ?? false)) {
                        $closedAt = $at;
                    }
                }
                $now = $current[(string) $record] ?? null;
                if ($start !== null && $closedAt !== null && $closedAt >= $from && ($stages[$now]['closed'] ?? false)) {
                    $cycle[] = $closedAt - $start;
                }
            }
        }

        // How many are in each stage now, and the longest there since when.
        $since = Stages::sinceMany($model, array_keys($current), $current);
        $now = array_fill_keys(array_keys($stages), 0);
        $oldest = array_fill_keys(array_keys($stages), null);
        foreach ($current as $key => $stage) {
            if (! isset($now[$stage])) {
                continue;
            }
            $now[$stage]++;
            if (isset($since[$key]) && ($oldest[$stage] === null || $since[$key] < $oldest[$stage])) {
                $oldest[$stage] = $since[$key];
            }
        }

        $out = [];
        foreach ($stages as $key => $stage) {
            $out[] = [
                'key' => $key,
                'label' => $stage['label'],
                'closed' => $stage['closed'],
                'entered' => $entered[$key],
                'left' => count($stays[$key]),
                'median' => self::median($stays[$key]),
                'p90' => self::percentile($stays[$key], 0.9),
                'now' => $now[$key],
                'oldest' => $oldest[$key],
            ];
        }

        return new self([
            'stages' => $out,
            'cycle' => ['count' => count($cycle), 'median' => self::median($cycle), 'p90' => self::percentile($cycle, 0.9)],
            'from' => $from,
            'to' => $to,
        ]);
    }

    /** The middle one, or the mean of the middle two; null of none. */
    public static function median(array $seconds): ?int
    {
        if ($seconds === []) {
            return null;
        }
        sort($seconds);
        $n = count($seconds);
        $mid = intdiv($n, 2);

        return $n % 2 ? $seconds[$mid] : intdiv($seconds[$mid - 1] + $seconds[$mid], 2);
    }

    /** The nearest-rank `$q` percentile; null of none. */
    public static function percentile(array $seconds, float $q): ?int
    {
        if ($seconds === []) {
            return null;
        }
        sort($seconds);

        return $seconds[max(0, (int) ceil($q * count($seconds)) - 1)];
    }

    public function toArray(): array
    {
        return $this->times;
    }

    public function jsonSerialize(): array
    {
        return $this->toArray();
    }
}
