<?php

namespace Elyra\Backend\History;

use BackedEnum;
use Closure;
use DateTimeInterface;
use Elyra\Backend\Assignments\Assignments;
use Elyra\Backend\Watchers\Watchers;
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

    /** The line the writes now put back (RFC 0091). */
    private static ?int $puttingBack = null;

    /**
     * Run `$write` with its lines under one batch id, saying it touches
     * `$size` rows. A batch inside a batch is the outer one; one row is
     * no batch, as in the model layer.
     */
    public static function batch(int $size, Closure $write): mixed
    {
        if (self::$batch !== null || $size < 2) {
            return $write();
        }
        self::$batch = [(string) Str::uuid(), $size];
        // Its watchers (RFC 0094) and each person assigned (RFC 0096) are
        // told once, when it's all written.
        Watchers::collect();
        Assignments::collect();
        try {
            $done = $write();
            self::$batch = null;
            Watchers::flush();
            Assignments::flush();

            return $done;
        } finally {
            self::$batch = null;
            Watchers::discard();
            Assignments::discard();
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

        // A person field's ids, named, so the line reads after they leave (RFC 0096).
        $people = [];
        foreach (Assignments::assigns($model) ? $model->assigneeFields() : [] as $field) {
            if (isset($changes[$field])) {
                array_push($people, ...array_filter($changes[$field], fn ($id) => $id !== null));
            }
        }
        $names = Assignments::names($people);
        // A team field's ids, named too (RFC 0102); a person's name wins a shared id.
        $teams = [];
        foreach (Assignments::assigns($model) && method_exists($model, 'teamFields') ? $model->teamFields() : [] as $field) {
            if (isset($changes[$field])) {
                array_push($teams, ...array_filter($changes[$field], fn ($id) => $id !== null));
            }
        }
        $names += $teams === [] ? [] : \Elyra\Backend\Teams\Teams::names($teams);
        $user = auth()->user();
        $title = method_exists($model, 'historyTitle') ? $model->historyTitle() : null;
        $titleValue = $title === null ? null : self::plain($model->getAttribute($title));
        DB::table(self::TABLE)->insert([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'title' => $titleValue === null ? null : mb_substr((string) $titleValue, 0, 255),
            'action' => $action,
            'changes' => json_encode((object) $changes),
            'names' => $names === [] ? null : json_encode((object) $names),
            'user_id' => $user ? (string) $user->getAuthIdentifier() : null,
            'user_name' => $user ? ($user->name ?? $user->email ?? null) : null,
            'batch' => self::$batch[0] ?? null,
            'batch_size' => self::$batch[1] ?? null,
            'put_back' => self::$puttingBack,
            'at' => time(),
        ]);
        // Who watches it is told (RFC 0094).
        Watchers::changed($model, $action, $changes);
    }

    /**
     * A line that isn't a write of the record's own (RFC 0097): an approval
     * asked, approved, declined, withdrawn or asked again, with `$changes`
     * (`{ field: [before, after] }`) and the people it names. Only for a
     * model that keeps its history (`ElyraHistory`).
     */
    public static function note(Model $model, string $action, array $changes, array $names): void
    {
        if (! method_exists($model, 'historyTitle')) {
            return;
        }
        $user = auth()->user();
        $title = $model->historyTitle();
        $titleValue = $title === null ? null : self::plain($model->getAttribute($title));
        DB::table(self::TABLE)->insert([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'title' => $titleValue === null ? null : mb_substr((string) $titleValue, 0, 255),
            'action' => $action,
            'changes' => json_encode((object) $changes),
            'names' => $names === [] ? null : json_encode((object) $names),
            'user_id' => $user ? (string) $user->getAuthIdentifier() : null,
            'user_name' => $user ? ($user->name ?? $user->email ?? null) : null,
            'at' => time(),
        ]);
    }

    /**
     * A record's lines, newest first, `$limit` of them; `$before` (a line's
     * id) for the page after it. Each as the desktop's `Line` reads it.
     */
    public static function lines(string $table, string $record, ?int $before = null, int $limit = 25): array
    {
        return self::read(DB::table(self::TABLE)
            ->where('model', $table)
            ->where('record', $record)
            ->when($before !== null, fn ($q) => $q->where('id', '<', $before))
            ->orderByDesc('id')
            ->limit($limit));
    }

    /**
     * The lines across records (RFC 0090), newest first: of `$filter`'s
     * `models` (none is no lines), by its `user`, `actions`, `since` and
     * `until`. A batch is one line, its newest, with `batch_size`.
     */
    public static function activity(array $filter, ?int $before = null, int $limit = 25): array
    {
        $models = $filter['models'] ?? [];
        if ($models === []) {
            return [];
        }

        return self::read(DB::table(self::TABLE)
            ->whereIn('model', $models)
            ->when(($filter['user'] ?? null) !== null, fn ($q) => $q->where('user_id', (string) $filter['user']))
            ->when(($filter['actions'] ?? []) !== [], fn ($q) => $q->whereIn('action', $filter['actions']))
            ->when(($filter['since'] ?? null) !== null, fn ($q) => $q->where('at', '>=', (int) $filter['since']))
            ->when(($filter['until'] ?? null) !== null, fn ($q) => $q->where('at', '<', (int) $filter['until']))
            ->when($before !== null, fn ($q) => $q->where('id', '<', $before))
            ->where(fn ($q) => $q->whereNull('batch')->orWhereIn('id', DB::table(self::TABLE)
                ->whereNotNull('batch')->groupBy('batch')->selectRaw('MAX(id)')))
            ->orderByDesc('id')
            ->limit($limit));
    }

    /** A batch's lines of these models, in the order written; `$after` a line's id. */
    public static function batchLines(string $batch, array $models, ?int $after = null, int $limit = 1000): array
    {
        return self::read(DB::table(self::TABLE)
            ->where('batch', $batch)
            ->whereIn('model', $models)
            ->when($after !== null, fn ($q) => $q->where('id', '>', $after))
            ->orderBy('id')
            ->limit($limit));
    }

    /** The users who wrote lines of these models, each once, by their newest name. */
    public static function users(array $models): array
    {
        if ($models === []) {
            return [];
        }

        return DB::table(self::TABLE)
            ->whereIn('id', DB::table(self::TABLE)
                ->whereNotNull('user_name')
                ->whereIn('model', $models)
                ->groupBy('user_id')
                ->selectRaw('MAX(id)'))
            ->orderBy('user_name')
            ->get(['user_id', 'user_name'])
            ->map(fn ($row) => ['id' => $row->user_id, 'name' => (string) $row->user_name])
            ->all();
    }

    /** The lines a query selects, as the desktop's `Line` reads them. */
    private static function read($query): array
    {
        return $query->get()
            ->map(fn ($row) => [
                'id' => (int) $row->id,
                'model' => $row->model,
                'record' => $row->record,
                'title' => $row->title,
                'at' => (int) $row->at,
                'user' => $row->user_name === null && $row->user_id === null
                    ? null
                    : ['id' => $row->user_id, 'name' => (string) $row->user_name],
                'action' => $row->action,
                'changes' => json_decode($row->changes) ?: (object) [],
                'names' => isset($row->names) && $row->names !== null ? json_decode($row->names) : null,
                'batch' => $row->batch,
                'batch_size' => $row->batch_size === null ? null : (int) $row->batch_size,
                'put_back' => $row->put_back === null ? null : (int) $row->put_back,
            ])
            ->all();
    }

    /**
     * Put a history line back (RFC 0091): `$model`'s fields the `updated`
     * line `$line` changed (only `$fields`, when given) get their values
     * from before it, in one save, a line of its own that says so. A field
     * changed after the line is left as it is, in `skipped` with who and
     * when. A line that isn't the record's change is a 404.
     */
    public static function putBack(Model $model, int $line, array $fields = []): array
    {
        $row = DB::table(self::TABLE)->find($line);
        abort_if(! $row || $row->model !== $model->getTable() || $row->record !== (string) $model->getKey()
            || $row->action !== 'updated', 404, __('Not found.'));

        $putBack = [];
        $skipped = [];
        $values = [];
        foreach (json_decode($row->changes, true) ?: [] as $field => [$before, $after]) {
            if ($fields !== [] && ! in_array($field, $fields, true)) {
                continue;
            }
            if (self::plain($model->getAttribute($field)) != $after) {
                if ($since = self::since($row, $field)) {
                    $skipped[$field] = $since;
                }
                continue;
            }
            $values[$field] = $before;
            $putBack[] = $field;
        }
        if ($values !== []) {
            self::$puttingBack = $line;
            try {
                $model->forceFill($values)->save();
            } finally {
                self::$puttingBack = null;
            }
        }

        return ['put_back' => $putBack, 'skipped' => (object) $skipped];
    }

    /**
     * Put a batch back (RFC 0091): each of its rows of `$query`'s model to
     * its own line's values from before, the ones `$ability` lets `$user`
     * change, under one new batch, in one transaction. The answer:
     * `{ put_back, failed: { id: message } }`.
     */
    public static function putBackBatch($query, string $batch, $user, ?string $ability = 'update'): array
    {
        $table = $query->getModel()->getTable();
        $lines = DB::table(self::TABLE)->where('batch', $batch)->where('model', $table)
            ->where('action', 'updated')->orderBy('id')->get();
        $failed = [];
        // A closure, not `fn`: `$failed` is filled by reference.
        $done = self::batch($lines->count(), function () use ($lines, $query, $user, $ability, &$failed) {
            return DB::transaction(function () use ($lines, $query, $user, $ability, &$failed) {
                $done = 0;
                foreach ($lines as $line) {
                    $model = (clone $query)->whereKey($line->record)->first();
                    if (! $model) {
                        $failed[$line->record] = __('Not found.');
                        continue;
                    }
                    if ($ability !== null) {
                        $answer = \Illuminate\Support\Facades\Gate::forUser($user)->inspect($ability, $model);
                        if ($answer->denied()) {
                            $failed[$line->record] = $answer->message() ?: __('This action is unauthorized.');
                            continue;
                        }
                    }
                    $one = self::putBack($model, (int) $line->id);
                    if ($one['put_back'] !== []) {
                        $done++;
                        continue;
                    }
                    $since = array_values((array) $one['skipped'])[0] ?? null;
                    $failed[$line->record] = match (true) {
                        $since !== null && $since['by'] !== null => __(':name changed it since.', ['name' => $since['by']['name']]),
                        $since !== null => __('It was changed since.'),
                        default => __('Nothing to put back.'),
                    };
                }

                return $done;
            });
        });

        return ['put_back' => $done, 'failed' => (object) $failed];
    }

    /** Who changed `$field` of `$line`'s record after it, and when. */
    private static function since(object $line, string $field): ?array
    {
        $later = DB::table(self::TABLE)->where('model', $line->model)->where('record', $line->record)
            ->where('id', '>', $line->id)->orderByDesc('id')->get();
        foreach ($later as $row) {
            if (array_key_exists($field, json_decode($row->changes, true) ?: [])) {
                return [
                    'by' => $row->user_name === null ? null : ['id' => $row->user_id, 'name' => (string) $row->user_name],
                    'at' => (int) $row->at,
                ];
            }
        }

        return null;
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
