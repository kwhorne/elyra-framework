<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;

/**
 * Work waited too long, and the user is told (RFC 0109): an overdue
 * record, or an approval still waiting. Kept for the desktop's list and
 * broadcast to it, linked to the record; its kind (`escalated`) is the
 * one an app's notice buttons (RFC 0103) name. Queued when the app has a
 * queue.
 */
class RecordEscalated extends Notification implements ShouldQueue
{
    use Queueable;

    /** @param  array  $about  `{ model, record, why }`, `why` `due` or `approval`. */
    public function __construct(public string $title, public string $url, public array $about) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        return ['title' => $this->title, 'body' => '', 'url' => $this->url, 'action' => 'escalated'] + $this->about;
    }
}
