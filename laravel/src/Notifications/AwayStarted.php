<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * Someone is away and the user decides in their place (RFC 0105): told
 * once, when the period starts, with what already waits. Kept for the
 * desktop's list and broadcast to it, linked to the inbox. Queued when the
 * app has a queue.
 */
class AwayStarted extends Notification implements ShouldQueue
{
    use Queueable;

    /** @param  array  $about  `{ for, until, waiting }`. */
    public function __construct(public string $title, public string $body, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => $this->title, 'body' => $this->body, 'url' => '/inbox', 'action' => 'away'] + $this->about;
    }
}
