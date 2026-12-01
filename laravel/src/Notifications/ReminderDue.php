<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * A reminder the user set is due (RFC 0095): kept for the desktop's list
 * and broadcast to it (RFC 0008), linked to its record, or to the
 * reminders when the record is gone. Queued when the app has a queue.
 */
class ReminderDue extends Notification implements ShouldQueue
{
    use Queueable;

    public function __construct(public array $reminder, public bool $gone = false) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        $r = $this->reminder;

        return [
            'title' => __('Reminder: :title', ['title' => $r['title'] ?? '#'.$r['record']]),
            'body' => mb_strimwidth($r['note'], 0, 200, '…'),
            'url' => $this->gone ? '/reminders' : '/'.$r['model'].'/'.$r['record'],
            'reminder' => $r['id'],
            // Its kind, for the desktop's *Done* and *Snooze* (RFC 0104).
            'action' => 'reminder',
            'model' => $r['model'],
            'record' => $r['record'],
            'gone' => $this->gone,
        ];
    }
}
