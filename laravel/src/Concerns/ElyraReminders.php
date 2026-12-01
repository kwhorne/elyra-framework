<?php

namespace Elyra\Backend\Concerns;

/**
 * On a model: a user may set a reminder on its records (RFC 0095), kept in
 * `elyra_reminders` (`ElyraBackend::reminders()` for its migration and the
 * schedule) and answered by `Route::elyraReminders(['invoices' =>
 * Invoice::class])`. When one is due, `php artisan elyra:reminders` tells
 * its user (`ReminderDue`).
 */
trait ElyraReminders
{
    /** The title a reminder keeps and its notification names the record by. */
    public function reminderTitle(): string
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
