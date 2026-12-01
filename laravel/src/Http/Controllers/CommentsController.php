<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Comments\Comments;
use Elyra\Backend\Events\CommentPosted;
use Elyra\Backend\Notifications\CommentMentioned;
use Elyra\Backend\Watchers\Watchers;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * A record's comments (RFC 0092), for the models `Route::elyraComments()`
 * names: read and posted through the model's `view` policy, changed by
 * their author or a user who may `comments.moderate`.
 */
class CommentsController
{
    /** GET /{resource}/{id}/comments: newest first, 25 a page, `?before=`. */
    public static function index(Request $request, string $model, string $id): array
    {
        $request->validate(['before' => ['nullable', 'integer']]);
        $record = self::record($model, $id);
        $before = $request->input('before');

        return Comments::list($record->getTable(), (string) $record->getKey(), $before === null ? null : (int) $before);
    }

    /**
     * GET /{resource}/{id}/comments/people?search=: who may be mentioned,
     * the users whose name starts with it (or whose email does) and who may
     * see the record themselves; eight at most.
     */
    public static function people(Request $request, string $model, string $id): array
    {
        $request->validate(['search' => ['nullable', 'string', 'max:100']]);
        $record = self::record($model, $id);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $search = trim((string) $request->input('search', ''));
        $like = str_replace(['\\', '%', '_'], ['\\\\', '\\%', '\\_'], $search).'%';

        return $users::query()
            ->when($search !== '', fn ($q) => $q->where(fn ($q) => $q->where('name', 'like', $like)
                ->orWhere('name', 'like', '% '.$like)->orWhere('email', 'like', $like)))
            ->orderBy('name')
            ->limit(50)
            ->get()
            ->filter(fn ($user) => Gate::forUser($user)->allows('view', $record))
            ->take(8)
            ->map(fn ($user) => ['id' => (string) $user->getAuthIdentifier(), 'name' => (string) ($user->name ?? $user->email)])
            ->values()
            ->all();
    }

    /** POST /{resource}/{id}/comments: `{ body }`; its mentions notified. */
    public static function store(Request $request, string $resource, string $model, string $id): array
    {
        $request->validate(['body' => ['required', 'string']]);
        $record = self::record($model, $id);
        $comment = Comments::post($record, $request->input('body'), $request->user());
        self::tell($resource, $record, $comment);
        $told = self::mention($resource, $record, $comment, [], $request->user());
        // Who watches it is told, and its author watches it (RFC 0094).
        Watchers::commented($record, $comment, $told, $request->user());

        return $comment;
    }

    /** PATCH /{resource}/{id}/comments/{comment}: `{ body }`, by its author or a moderator. */
    public static function update(Request $request, string $resource, string $model, string $id, string $comment): array
    {
        $request->validate(['body' => ['required', 'string']]);
        $record = self::record($model, $id);
        $was = self::changeable($request, $record, (int) $comment);
        $now = Comments::edit($was['id'], $request->input('body'));
        self::tell($resource, $record, $now);
        // Only the people it mentions now and didn't before.
        self::mention($resource, $record, $now, array_column($was['mentions'], 'id'), $request->user());

        return $now;
    }

    /** DELETE /{resource}/{id}/comments/{comment}: by its author or a moderator. */
    public static function destroy(Request $request, string $resource, string $model, string $id, string $comment)
    {
        $record = self::record($model, $id);
        $was = self::changeable($request, $record, (int) $comment);
        \Illuminate\Support\Facades\DB::table(Comments::TABLE)->where('id', $was['id'])->delete();
        self::tell($resource, $record, $was, true);

        return response()->noContent();
    }

    /** The record, after its `view` policy. */
    private static function record(string $model, string $id): Model
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);

        return $record;
    }

    /** The record's comment `$id`, if the user may change it. */
    private static function changeable(Request $request, Model $record, int $id): array
    {
        $comment = Comments::find($id);
        abort_if(! $comment || $comment['model'] !== $record->getTable()
            || $comment['record'] !== (string) $record->getKey(), 404, __('Not found.'));
        $user = $request->user();
        abort_unless(Comments::isAuthor($comment, $user) || $user?->can('comments.moderate'), 403,
            __('Only its author may change a comment.'));

        return $comment;
    }

    /** The windows that have the record open hear it. */
    private static function tell(string $resource, Model $record, array $comment, bool $deleted = false): void
    {
        // Telling them mustn't undo the write: they read again on reconnect.
        try {
            broadcast(new CommentPosted(trim($resource, '/').'.'.$record->getKey(), $comment, $deleted))->toOthers();
        } catch (\Throwable $e) {
            report($e);
        }
    }

    /**
     * Each person the comment mentions, but not `$already` and not its
     * author, if they may see the record; the ids of those told.
     */
    private static function mention(string $resource, Model $record, array $comment, array $already, $author): array
    {
        $told = [];
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $title = method_exists($record, 'commentTitle') ? $record->commentTitle() : '#'.$record->getKey();
        $url = '/'.trim($resource, '/').'/'.$record->getKey();
        foreach ($comment['mentions'] as $mention) {
            if (in_array($mention['id'], $already, true)
                || ($author && $mention['id'] === (string) $author->getAuthIdentifier())) {
                continue;
            }
            $user = $users::find($mention['id']);
            if (! $user || ! Gate::forUser($user)->allows('view', $record)) {
                continue;
            }
            try {
                $user->notify(new CommentMentioned($comment, $title, $url));
                $told[] = (string) $mention['id'];
            } catch (\Throwable $e) {
                report($e);
            }
        }

        return $told;
    }
}
