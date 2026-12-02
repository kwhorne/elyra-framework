<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\Due\Due;
use Illuminate\Console\Command;

/**
 * `php artisan elyra:due` (RFC 0106): tells the person assigned to each
 * record due tomorrow (on the morning before) or overdue, once each.
 * `ElyraBackend::due([...])` schedules it every minute.
 */
class DueCommand extends Command
{
    protected $signature = 'elyra:due';

    protected $description = 'Tell the people assigned what is due soon or overdue';

    public function handle(): int
    {
        $told = Due::tell();
        $this->info("{$told} told.");

        return self::SUCCESS;
    }
}
