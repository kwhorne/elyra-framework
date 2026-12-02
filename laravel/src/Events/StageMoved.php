<?php

namespace Elyra\Backend\Events;

use Illuminate\Database\Eloquent\Model;

/**
 * A record moved from one stage to the next (RFC 0107), after it's
 * written: for what the app does on entering a stage (assign it, set a
 * due date, tell a team). `$by` is null for a console command or a queue.
 */
class StageMoved
{
    public function __construct(public Model $record, public ?string $from, public string $to, public $by = null) {}
}
