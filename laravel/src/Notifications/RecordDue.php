<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * A record assigned to the user is due soon, or overdue (RFC 0106): kept
 * for the desktop's list and broadcast to it, linked to the record.
 * Queued when the app has a queue.
 */
class RecordDue extends Notification implements ShouldQueue
{
    use Queueable;

    /** @param  array  $about  `{ model, record, kind, due }`. */
    public function __construct(public string $title, public string $url, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => $this->title, 'body' => '', 'url' => $this->url, 'action' => 'due'] + $this->about;
    }
}
