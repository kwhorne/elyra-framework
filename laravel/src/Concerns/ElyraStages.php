<?php

namespace Elyra\Backend\Concerns;

use Elyra\Backend\Stages\Stages;
use Illuminate\Database\Eloquent\Builder;

/**
 * On a model: its stage (RFC 0107), where its work is, and the ways it
 * moves on. The model declares them, in order, the first a new record's:
 *
 *     use ElyraStages;
 *     protected $stageField = 'stage';   // `stage` unless it says
 *
 *     protected function stages(): array
 *     {
 *         return [
 *             'new'     => ['next' => ['open']],
 *             'open'    => ['label' => 'In progress', 'next' => ['waiting', 'solved']],
 *             'waiting' => ['next' => ['open', 'solved']],
 *             'solved'  => ['next' => ['open'], 'closed' => true, 'ability' => 'close'],
 *         ];
 *     }
 *
 * A stage without `next` may go to any other; `ability` is the policy's
 * (`update` without); `approved` needs the record approved (RFC 0097);
 * `closed` is done: out of the inbox, the team's queue and the due
 * notices; `stale` (`'3 days'`, RFC 0110) how long in it is too long. A write that breaks a rule is refused, 422 with why, or 403;
 * `Stages::force()` for a seeder or an import.
 */
trait ElyraStages
{
    public static function bootElyraStages(): void
    {
        static::creating(fn ($model) => Stages::creating($model));
        static::created(fn ($model) => Stages::created($model));
        static::updating(fn ($model) => Stages::updating($model));
        static::updated(fn ($model) => Stages::updated($model));
    }

    /** The stage field: `$stageField`, `stage` unless it says. */
    public function stageField(): string
    {
        return property_exists($this, 'stageField') && $this->stageField ? (string) $this->stageField : 'stage';
    }

    /** The model's `stages()`, as it declares them. */
    public function stageDefinitions(): array
    {
        return method_exists($this, 'stages') ? (array) $this->stages() : [];
    }

    /** Whether it's in a closed stage: done. */
    public function isClosed(): bool
    {
        return in_array((string) $this->getAttribute($this->stageField()), Stages::closed($this), true);
    }

    /** The records not in a closed stage. */
    public function scopeOpen(Builder $query): Builder
    {
        return Stages::open($query);
    }

    /** The records in any of `$stages` (keys, `_open` or `_closed`). */
    public function scopeInStage(Builder $query, string|array $stages): Builder
    {
        Stages::filter($query, $this->stageField(), (array) $stages);

        return $query;
    }
}
