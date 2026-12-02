<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\Due\Due;
use Elyra\Backend\Escalations\Escalations;
use Illuminate\Console\Command;

/**
 * `php artisan elyra:due` (RFC 0106): tells the person assigned to each
 * record due tomorrow (on the morning before) or overdue, once each; and
 * escalates (RFC 0109) what waited too long to whoever the model names.
 * `--now` (Unix seconds) runs it as at that moment, for a test or a replay.
 * `ElyraBackend::due([...])` schedules it every minute.
 */
class DueCommand extends Command
{
    protected $signature = 'elyra:due {--now= : Unix seconds, as if it were then}';

    protected $description = 'Tell the people assigned what is due soon or overdue, and escalate what waited too long';

    public function handle(): int
    {
        $now = $this->option('now') !== null ? (int) $this->option('now') : null;
        $told = Due::tell($now);
        $escalated = Escalations::tell($now);
        $this->info("{$told} told, {$escalated} escalated.");

        return self::SUCCESS;
    }
}
