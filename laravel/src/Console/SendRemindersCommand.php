<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\Reminders\Reminders;
use Illuminate\Console\Command;

/**
 * `php artisan elyra:reminders` (RFC 0095): tells each reminder that's due.
 * `ElyraBackend::reminders()` schedules it every minute.
 */
class SendRemindersCommand extends Command
{
    protected $signature = 'elyra:reminders';

    protected $description = 'Tell the users the reminders that are due';

    public function handle(): int
    {
        $told = Reminders::tellDue(time());
        $this->info("{$told} reminders told.");

        return self::SUCCESS;
    }
}
