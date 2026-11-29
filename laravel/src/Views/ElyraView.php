<?php

namespace Elyra\Backend\Views;

use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/**
 * One saved view of a list (RFC 0076): a user's, or shared with the team.
 *
 * @property int $id
 * @property int $user_id
 * @property string $list
 * @property string $name
 * @property array $definition
 * @property bool $shared
 */
class ElyraView extends Model
{
    protected $table = 'elyra_views';

    protected $fillable = ['user_id', 'list', 'name', 'definition', 'shared'];

    protected $casts = ['definition' => 'array', 'shared' => 'boolean'];

    public function user(): BelongsTo
    {
        return $this->belongsTo(config('auth.providers.users.model', 'App\\Models\\User'));
    }

    /** What `$user` sees of a list: their own views, and the shared ones. */
    public function scopeVisibleTo(Builder $query, Model $user, string $list): Builder
    {
        return $query->where('list', $list)->where(function (Builder $q) use ($user) {
            $q->where('user_id', $user->getKey())->orWhere('shared', true);
        });
    }

    /** Whether `$user` may change or delete it: their own, or a shared one when they may share. */
    public function editableBy(Model $user): bool
    {
        return $this->user_id === $user->getKey() || ($this->shared && self::mayShare($user));
    }

    /** Whether `$user` may share views: the app's ability `elyra.views.share` (a Gate, or a permission). */
    public static function mayShare(Model $user): bool
    {
        return method_exists($user, 'can') && $user->can('elyra.views.share');
    }

    /** As the desktop reads it: the view's own keys, and who it's whose. */
    public function toDesktop(Model $user): array
    {
        return array_merge($this->definition ?? [], [
            'id' => (string) $this->id,
            'name' => $this->name,
            'shared' => $this->shared,
            'mine' => $this->user_id === $user->getKey(),
            'owner' => $this->user?->name,
            'editable' => $this->editableBy($user),
        ]);
    }
}
