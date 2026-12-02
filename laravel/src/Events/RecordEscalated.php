<?php

namespace Elyra\Backend\Events;

use Illuminate\Database\Eloquent\Model;

/**
 * Work that waited too long was escalated (RFC 0109), after the people
 * named were told: for a webhook or a chat message. `$why` is `due` or
 * `approval`; `$to` the users told this time.
 */
class RecordEscalated
{
    public function __construct(public Model $record, public string $why, public array $to) {}
}
