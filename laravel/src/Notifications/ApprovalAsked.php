<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * The user is asked to approve a record (RFC 0097), or asked again after a
 * change to one they approved: kept for the desktop's list and broadcast to it
 * (RFC 0008), linked to the record. Queued when the app has a queue.
 */
class ApprovalAsked extends Notification implements ShouldQueue
{
    use Queueable;

    /** @param  array  $about  `{ model, record, state }`. */
    public function __construct(public string $title, public string $body, public string $url, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => $this->title, 'body' => $this->body, 'url' => $this->url, 'action' => 'approval'] + $this->about;
    }
}
