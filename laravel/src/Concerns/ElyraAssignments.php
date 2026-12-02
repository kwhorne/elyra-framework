<?php

namespace Elyra\Backend\Concerns;

use Elyra\Backend\Assignments\Assignments;
use Illuminate\Support\Str;

/**
 * On a model: its person fields (RFC 0096), each a user's id, the ones
 * `$assignees` names. When one changes to someone other than the user
 * making the change, that person gets `RecordAssigned`; with
 * `ElyraWatchers` they watch the record from then on; with
 * `ElyraHistory` its lines name them.
 *
 *     use ElyraAssignments;
 *     protected $assignees = ['handler_id'];
 *     protected $teamFields = ['queue_id']; // RFC 0102: a team's, taken by one of it
 *     protected $dueField = 'due_on';       // RFC 0106: due by that day (or moment)
 */
trait ElyraAssignments
{
    public static function bootElyraAssignments(): void
    {
        static::created(fn ($model) => Assignments::changed($model, true));
        static::updated(fn ($model) => Assignments::changed($model, false));
    }

    /** The person fields: `$assignees`. */
    public function assigneeFields(): array
    {
        return property_exists($this, 'assignees') ? (array) $this->assignees : [];
    }

    /** The team fields (RFC 0102): `$teamFields`, a team's key each. */
    public function teamFields(): array
    {
        return property_exists($this, 'teamFields') ? (array) $this->teamFields : [];
    }

    /** The due field (RFC 0106): `$dueField`, a date, or a date and time when cast so. */
    public function dueField(): ?string
    {
        return property_exists($this, 'dueField') && $this->dueField ? (string) $this->dueField : null;
    }

    /** The records that are overdue (RFC 0106). */
    public function scopeOverdue($query)
    {
        \Elyra\Backend\Due\Due::overdue($query);

        return $query;
    }

    /** The records due before `$at` (Unix seconds), overdue included (RFC 0106). */
    public function scopeDueBefore($query, int $at)
    {
        \Elyra\Backend\Due\Due::dueBefore($query, $at);

        return $query;
    }

    /** What a notice calls one record of the model: "case". */
    public function assignedName(): string
    {
        return Str::lower(Str::snake(class_basename($this), ' '));
    }

    /** What a notice calls many: "cases". */
    public function assignedNames(): string
    {
        return Str::plural($this->assignedName());
    }

    /** Where the record's page is: `/{table}/{id}` unless a model says. */
    public function assignedUrl(): string
    {
        return '/'.$this->getTable().'/'.$this->getKey();
    }

    /** The title a notice names the record by. */
    public function assignedTitle(): string
    {
        foreach (['watchedTitle', 'commentTitle'] as $method) {
            if (method_exists($this, $method)) {
                return $this->{$method}();
            }
        }
        $titled = method_exists($this, 'historyTitle') ? $this->historyTitle() : null;
        foreach (array_filter([$titled, 'name', 'title', 'number']) as $column) {
            if (isset($this->attributes[$column]) && $this->attributes[$column] !== '') {
                return (string) $this->attributes[$column];
            }
        }

        return '#'.$this->getKey();
    }
}
