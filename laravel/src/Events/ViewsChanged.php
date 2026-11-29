<?php

namespace Elyra\Backend\Events;

use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Broadcasting\PrivateChannel;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Database\Eloquent\Model;

/**
 * A list's saved views changed (RFC 0076): sent on the user's own channel
 * (App.Models.User.{id}), where their other machines read the list again.
 */
class ViewsChanged implements ShouldBroadcastNow
{
    use InteractsWithSockets;

    public function __construct(public Model $user, public string $list) {}

    public function broadcastOn(): array
    {
        return [new PrivateChannel(str_replace('\\', '.', $this->user::class).'.'.$this->user->getKey())];
    }

    public function broadcastAs(): string
    {
        return 'ElyraViewsChanged';
    }

    public function broadcastWith(): array
    {
        return ['list' => $this->list];
    }
}
