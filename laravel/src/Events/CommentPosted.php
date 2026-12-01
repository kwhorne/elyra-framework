<?php

namespace Elyra\Backend\Events;

use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Broadcasting\PrivateChannel;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;

/**
 * A comment posted, changed or deleted on a record (RFC 0092): sent on the
 * record's channel, `{resource}.{id}`, to the windows that have it open.
 * `deleted` says it's gone.
 */
class CommentPosted implements ShouldBroadcastNow
{
    use InteractsWithSockets;

    public function __construct(public string $channel, public array $comment, public bool $deleted = false) {}

    public function broadcastOn(): array
    {
        return [new PrivateChannel($this->channel)];
    }

    public function broadcastAs(): string
    {
        return 'ElyraComment';
    }

    public function broadcastWith(): array
    {
        return ['comment' => $this->comment, 'deleted' => $this->deleted];
    }
}
