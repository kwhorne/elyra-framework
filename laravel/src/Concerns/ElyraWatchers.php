<?php

namespace Elyra\Backend\Concerns;

use Illuminate\Support\Str;

/**
 * On a model: its records may be watched (RFC 0094), kept in
 * `elyra_watchers` (`ElyraBackend::watchers()` for its migration) and
 * answered by `Route::elyraWatchers(['invoices' => Invoice::class])`.
 *
 *     use ElyraHistory, ElyraComments, ElyraWatchers;
 *
 * A watcher is told (`RecordChanged`) when someone else changes, deletes
 * or restores the record (its history's lines, `ElyraHistory`) or
 * comments on it (`ElyraComments`).
 */
trait ElyraWatchers
{
    /** What a notice calls one record of the model: "invoice". */
    public function watchedName(): string
    {
        return Str::lower(Str::snake(class_basename($this), ' '));
    }

    /** What a notice calls many: "invoices". */
    public function watchedNames(): string
    {
        return Str::plural($this->watchedName());
    }

    /** The title a notice names the record by. */
    public function watchedTitle(): string
    {
        if (method_exists($this, 'commentTitle')) {
            return $this->commentTitle();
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
