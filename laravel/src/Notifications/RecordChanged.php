<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * A record the user watches changed, was deleted or restored, or was
 * commented on (RFC 0094): kept for the desktop's list and broadcast to it
 * (RFC 0008), with a link to the record. Queued when the app has a queue.
 */
class RecordChanged extends Notification implements ShouldQueue
{
    use Queueable;

    /**
     * @param  array  $about  `{ model, record, action, count }`: what it's about.
     */
    public function __construct(public string $title, public string $body, public string $url, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return [
            'title' => $this->title,
            'body' => $this->body,
            'url' => $this->url,
        ] + $this->about;
    }
}
