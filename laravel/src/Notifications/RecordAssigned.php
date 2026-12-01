<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * A record was assigned to the user (RFC 0096): kept for the desktop's
 * list and broadcast to it (RFC 0008), linked to the record, or to the
 * list for many. Queued when the app has a queue.
 */
class RecordAssigned extends Notification implements ShouldQueue
{
    use Queueable;

    /** @param  array  $about  `{ model, record, count }`. */
    public function __construct(public string $title, public string $url, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => $this->title, 'body' => '', 'url' => $this->url, 'action' => 'assigned'] + $this->about;
    }
}
