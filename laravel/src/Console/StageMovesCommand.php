<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\History\History;
use Elyra\Backend\Stages\Stages;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/**
 * `php artisan elyra:stage-moves --from-history` (RFC 0110): the moves of
 * the records from before `ElyraBackend::stages()`, written once. From
 * the history's lines (RFC 0089) where the model keeps one; else only a
 * record's first stage, at its `created_at`, so its time in a later stage
 * stays unknown until it next moves. A record with moves already is left
 * as it is, so it can run again.
 */
class StageMovesCommand extends Command
{
    protected $signature = 'elyra:stage-moves {--from-history : Write the moves of the records that have none}';

    protected $description = 'Fill in the moves between stages of the records from before they were kept';

    public function handle(): int
    {
        if (! $this->option('from-history')) {
            $this->error('Say --from-history: the moves of the records that have none, written once.');

            return self::FAILURE;
        }
        if (! Stages::keeps()) {
            $this->error('The moves aren\'t kept: ElyraBackend::stages(), then php artisan migrate.');

            return self::FAILURE;
        }
        $history = Schema::hasTable(History::TABLE);
        $written = 0;
        foreach (Stages::models() as $class) {
            $model = new $class;
            $field = $model->stageField();
            $first = array_key_first(Stages::of($model));
            $table = $model->getTable();
            $moved = DB::table(Stages::MOVES)->where('model', $table)->distinct()->pluck('record')->map(fn ($r) => (string) $r)->flip();
            $lines = $history && method_exists($model, 'historyTitle');
            $class::query()->select([$model->getKeyName(), $field] + ($model->usesTimestamps() ? [2 => $model->getCreatedAtColumn()] : []))
                ->chunkById(500, function ($records) use ($table, $field, $first, $moved, $lines, $model, &$written) {
                    $rows = [];
                    foreach ($records as $record) {
                        $key = (string) $record->getKey();
                        if (isset($moved[$key])) {
                            continue;
                        }
                        $moves = $lines ? self::fromHistory($table, $key, $field) : [];
                        if ($moves === [] && $model->usesTimestamps() && $record->getAttribute($model->getCreatedAtColumn())) {
                            $moves = [['from' => null, 'to' => (string) $first, 'at' => $record->getAttribute($model->getCreatedAtColumn())->getTimestamp(), 'by_id' => null, 'by_name' => null]];
                        }
                        foreach ($moves as $move) {
                            $rows[] = ['model' => $table, 'record' => $key] + $move;
                        }
                    }
                    if ($rows !== []) {
                        DB::table(Stages::MOVES)->insert($rows);
                        $written += count($rows);
                    }
                });
        }
        $this->info("{$written} moves written.");

        return self::SUCCESS;
    }

    /** A record's moves, as its history's lines say: each change of its stage. */
    private static function fromHistory(string $table, string $key, string $field): array
    {
        $moves = [];
        $lines = DB::table(History::TABLE)->where('model', $table)->where('record', $key)->orderBy('at')->orderBy('id')
            ->get(['action', 'changes', 'user_id', 'user_name', 'at']);
        foreach ($lines as $line) {
            $changes = json_decode((string) $line->changes, true);
            if (! is_array($changes) || ! isset($changes[$field]) || ! is_array($changes[$field])) {
                continue;
            }
            [$before, $after] = array_pad($changes[$field], 2, null);
            if ($after === null || $after === '') {
                continue;
            }
            $moves[] = [
                'from' => $line->action === 'created' || $before === null || $before === '' ? null : (string) $before,
                'to' => (string) $after,
                'at' => (int) $line->at,
                'by_id' => $line->user_id,
                'by_name' => $line->user_name,
            ];
        }

        return $moves;
    }
}
