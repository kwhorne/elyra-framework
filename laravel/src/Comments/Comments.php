<?php

namespace Elyra\Backend\Comments;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

/**
 * Comments on a record (RFC 0092), in `elyra_comments`: plain text with
 * `@[name](id)` for a mention, each the desktop's `Comment`.
 */
final class Comments
{
    /** The table the comments are kept in (the package's migration). */
    public const TABLE = 'elyra_comments';

    /** The longest comment, in characters. */
    public const MAX_LENGTH = 10000;

    /** The people `$body` mentions: each `@[name](id)`, in order, each once. */
    public static function mentions(string $body): array
    {
        preg_match_all('/@\[([^\[\]\n]+)\]\(([^()\s]+)\)/', $body, $found, PREG_SET_ORDER);
        $out = [];
        foreach ($found as [, $name, $id]) {
            $out[$id] ??= ['id' => $id, 'name' => $name];
        }

        return array_values($out);
    }

    /** Post a comment on `$model`, by `$user`. */
    public static function post(Model $model, string $body, $user): array
    {
        $body = self::checked($body);
        $id = DB::table(self::TABLE)->insertGetId([
            'model' => $model->getTable(),
            'record' => (string) $model->getKey(),
            'title' => method_exists($model, 'commentTitle') ? mb_substr($model->commentTitle(), 0, 255) : null,
            'author_id' => $user ? (string) $user->getAuthIdentifier() : null,
            'author_name' => $user ? ($user->name ?? $user->email ?? null) : null,
            'body' => $body,
            'mentions' => json_encode(self::mentions($body)),
            'at' => time(),
        ]);

        return self::find($id);
    }

    /** Change a comment's body. */
    public static function edit(int $id, string $body): array
    {
        $body = self::checked($body);
        DB::table(self::TABLE)->where('id', $id)->update([
            'body' => $body,
            'mentions' => json_encode(self::mentions($body)),
            'edited_at' => time(),
        ]);

        return self::find($id);
    }

    /** The comment `$id`, or null. */
    public static function find(int $id): ?array
    {
        $row = DB::table(self::TABLE)->find($id);

        return $row ? self::shape($row) : null;
    }

    /** A record's comments, newest first, `$limit` of them, before the comment `$before`. */
    public static function list(string $table, string $record, ?int $before = null, int $limit = 25): array
    {
        return DB::table(self::TABLE)
            ->where('model', $table)
            ->where('record', $record)
            ->when($before !== null, fn ($q) => $q->where('id', '<', $before))
            ->orderByDesc('id')
            ->limit($limit)
            ->get()
            ->map(fn ($row) => self::shape($row))
            ->all();
    }

    /**
     * The comments across records (RFC 0093), newest first, 25 a page:
     * `$filter`'s `models` (tables), `user` (the author), `actions` (which,
     * when given, must name `commented`), `since` and `until`.
     */
    public static function activity(array $filter, ?int $before = null, int $limit = 25): array
    {
        $actions = $filter['actions'] ?? [];
        if (($filter['models'] ?? []) === [] || ($actions !== [] && ! in_array('commented', $actions, true))) {
            return [];
        }

        return DB::table(self::TABLE)
            ->whereIn('model', $filter['models'])
            ->when(($filter['user'] ?? null) !== null, fn ($q) => $q->where('author_id', $filter['user']))
            ->when(($filter['since'] ?? null) !== null, fn ($q) => $q->where('at', '>=', $filter['since']))
            ->when(($filter['until'] ?? null) !== null, fn ($q) => $q->where('at', '<', $filter['until']))
            ->when($before !== null, fn ($q) => $q->where('id', '<', $before))
            ->orderByDesc('id')
            ->limit($limit)
            ->get()
            ->map(fn ($row) => self::shape($row))
            ->all();
    }

    /** Who wrote these tables' comments: each once, with their newest name. */
    public static function authors(array $models): array
    {
        if ($models === []) {
            return [];
        }

        return DB::table(self::TABLE)
            ->whereIn('id', DB::table(self::TABLE)
                ->whereNotNull('author_name')
                ->whereIn('model', $models)
                ->groupBy('author_id')
                ->selectRaw('MAX(id)'))
            ->orderBy('author_name')
            ->get(['author_id', 'author_name'])
            ->map(fn ($row) => ['id' => $row->author_id, 'name' => (string) $row->author_name])
            ->all();
    }

    /** Whether `$user` wrote the comment. */
    public static function isAuthor(array $comment, $user): bool
    {
        return $user !== null && $comment['author'] !== null
            && $comment['author']['id'] === (string) $user->getAuthIdentifier();
    }

    private static function checked(string $body): string
    {
        $body = trim($body);
        if ($body === '') {
            throw ValidationException::withMessages(['body' => [__("A comment can't be empty.")]]);
        }
        if (mb_strlen($body) > self::MAX_LENGTH) {
            throw ValidationException::withMessages(['body' => [__('A comment is at most :max characters.', ['max' => self::MAX_LENGTH])]]);
        }

        return $body;
    }

    private static function shape(object $row): array
    {
        return [
            'id' => (int) $row->id,
            'model' => $row->model,
            'record' => $row->record,
            'title' => $row->title,
            'at' => (int) $row->at,
            'author' => $row->author_name === null ? null : ['id' => $row->author_id, 'name' => (string) $row->author_name],
            'body' => $row->body,
            'mentions' => json_decode($row->mentions, true) ?: [],
            'edited_at' => $row->edited_at === null ? null : (int) $row->edited_at,
        ];
    }
}
