<?php

namespace Elyra\Backend\Concerns;

use Elyra\Backend\Approvals\Approvals;
use Illuminate\Database\Eloquent\Builder;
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
        return $this->scopeApprovalState($query, 'approved');
    }

    /**
     * Only the records whose current approval is any of `$states`
     * (RFC 0098): `waiting`, `approved`, `declined`, `none` (never asked
     * or withdrawn) and `mine` (waiting for `$user`, the signed-in user by
     * default).
     */
    public function scopeApprovalState(Builder $query, string|array $states, $user = null): Builder
    {
        $user ??= auth()->user();
        Approvals::filter($query, (array) $states, $user ? (string) $user->getAuthIdentifier() : null);

        return $query;
    }

    /** Only the records waiting for `$user`'s approval (RFC 0098). */
    public function scopeWaitingFor(Builder $query, $user): Builder
    {
        Approvals::filter($query, ['mine'], (string) $user->getAuthIdentifier());

        return $query;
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
