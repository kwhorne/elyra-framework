<?php

namespace Elyra\Backend\History;

use BackedEnum;
use Closure;
use DateTimeInterface;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use JsonSerializable;
use UnitEnum;

/**
 * A record's history (RFC 0089): who changed what, and when. A model that
 * uses `ElyraHistory` writes a line to `elyra_history` for each create,
 * update, delete and restore; `Route::elyraHistory()` reads them back in the
 * shape the desktop's `History` shows. A many-row write (`elyraUpdateMany`,
 * `elyraDestroyMany`, `elyraRestoreMany`) runs in `History::batch()`, so its
 * lines share one id.
 */
final class History
{
    /** The table the lines are kept in (the package's migration). */
    public const TABLE = 'elyra_history';

    /** Columns a line never has: the row's own bookkeeping. */
    private const BOOKKEEPING = ['created_at', 'updated_at', 'deleted_at'];

    /** @var array{0: string, 1: int}|null The batch the writes now are in. */
    private static ?array $batch = null;

    /**
     * Run `$write` with its lines under one batch id, saying it touches
     * `$size` rows. A batch inside a batch is the outer one.
     */
    public static function batch(int $size, Closure $write): mixed
    {
        if (self::$batch !== null) {
            return $write();
        }
        self::$batch = [(string) Str::uuid(), $size];
        try {
            return $write();
        } finally {
            self::$batch = null;
        }
    }

    /** A line for `$model`: `created`, `updated`, `deleted` or `restored`. */
    public static function record(Model $model, string $action): void
    {
        $skip = array_merge(self::BOOKKEEPING, $model->getHidden(), self::hiddenOf($model));
        $changes = [];
        if ($action === 'created') {
            foreach ($model->getAttributes() as $key => $_) {
                if (! in_array($key, $skip, true)) {
                    $changes[$key] = [null, self::plain($model->getAttribute($key))];
                }
            }
        } elseif ($action === 'updated') {
            // `updated` comes before the original is synced: it's still the before.
            foreach (array_keys($model->getChanges()) as $key) {
                if (in_array($key, $skip, true)) {
                    continue;
                }
                $before = self::plain($model->getOriginal($key));
                $after = self::plain($model->getAttribute($key));
                if ($before !== $after) {
                    $changes[$key] = [$before, $after];
                }
            }
            if ($changes === []) {
                return;
            }
        }

        $user = auth()->user();
        DB::table(self::TABLE)->insert([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'action' => $action,
            'changes' => json_encode((object) $changes),
            'user_id' => $user ? (string) $user->getAuthIdentifier() : null,
            'user_name' => $user ? ($user->name ?? $user->email ?? null) : null,
            'batch' => self::$batch[0] ?? null,
            'batch_size' => self::$batch[1] ?? null,
            'at' => time(),
        ]);
    }

    /**
     * A record's lines, newest first, `$limit` of them; `$before` (a line's
     * id) for the page after it. Each as the desktop's `Line` reads it.
     */
    public static function lines(string $table, string $record, ?int $before = null, int $limit = 25): array
    {
        return DB::table(self::TABLE)
            ->where('model', $table)
            ->where('record', $record)
            ->when($before !== null, fn ($q) => $q->where('id', '<', $before))
            ->orderByDesc('id')
            ->limit($limit)
            ->get()
            ->map(fn ($row) => [
                'id' => (int) $row->id,
                'at' => (int) $row->at,
                'user' => $row->user_name === null && $row->user_id === null
                    ? null
                    : ['id' => $row->user_id, 'name' => (string) $row->user_name],
                'action' => $row->action,
                'changes' => json_decode($row->changes) ?: (object) [],
                'batch' => $row->batch,
                'batch_size' => $row->batch_size === null ? null : (int) $row->batch_size,
            ])
            ->all();
    }

    /** Take away the lines older than `$seconds`; how many went. */
    public static function prune(int $seconds): int
    {
        return DB::table(self::TABLE)->where('at', '<', time() - $seconds)->delete();
    }

    /** The fields a model leaves out of its history: `$historyHidden`. */
    private static function hiddenOf(Model $model): array
    {
        return method_exists($model, 'historyHidden') ? $model->historyHidden() : [];
    }

    /** A value as JSON has it: a date as ISO 8601, an enum as its value. */
    private static function plain(mixed $value): mixed
    {
        return match (true) {
            $value instanceof DateTimeInterface => $value->format(DateTimeInterface::ATOM),
            $value instanceof BackedEnum => $value->value,
            $value instanceof UnitEnum => $value->name,
            $value instanceof JsonSerializable, is_object($value) => json_decode(json_encode($value), true),
            default => $value,
        };
    }
}
