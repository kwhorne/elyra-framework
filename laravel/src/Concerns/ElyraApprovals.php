<?php

namespace Elyra\Backend\Concerns;

use Elyra\Backend\Approvals\Approvals;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

/**
 * On a model: its records may be sent to someone to approve (RFC 0097),
 * kept in `elyra_approvals` (`ElyraBackend::approvals()` for its migration)
 * and answered by `Route::elyraApprovals(['invoices' => Invoice::class])`.
 * A change to one of `$approvalFields` (every field but the bookkeeping,
 * unless it says) on an approved record puts it back to waiting, asked of
 * the same person.
 *
 *     use ElyraApprovals;
 *     protected $approvalFields = ['total', 'customer_id'];
 */
trait ElyraApprovals
{
    public static function bootElyraApprovals(): void
    {
        static::updated(fn ($model) => Approvals::changed($model));
    }

    /** The fields whose change undoes an approval; null for all but the bookkeeping. */
    public function approvalFields(): ?array
    {
        return property_exists($this, 'approvalFields') ? (array) $this->approvalFields : null;
    }

    /** Whether its current approval is approved. */
    public function isApproved(): bool
    {
        return (Approvals::current($this)['state'] ?? null) === 'approved';
    }

    /** Only the records whose current approval is approved. */
    public function scopeApproved(Builder $query): Builder
    {
        $table = $this->getTable();
        $current = DB::table(Approvals::TABLE)->where('model', $table)->groupBy('record')->selectRaw('MAX(id)');
        $approved = DB::table(Approvals::TABLE)->whereIn('id', $current)->where('state', 'approved')->select('record');

        return $query->whereIn($this->qualifyColumn($this->getKeyName()), $approved);
    }

    /** What a notice calls one record of the model: "invoice". */
    public function approvalName(): string
    {
        return Str::lower(Str::snake(class_basename($this), ' '));
    }

    /** The title a notice names the record by. */
    public function approvalTitle(): string
    {
        foreach (['assignedTitle', 'watchedTitle', 'commentTitle'] as $method) {
            if (method_exists($this, $method)) {
                return $this->{$method}();
            }
        }
        foreach (['name', 'title', 'number'] as $column) {
            if (isset($this->attributes[$column]) && $this->attributes[$column] !== '') {
                return (string) $this->attributes[$column];
            }
        }

        return '#'.$this->getKey();
    }
}
