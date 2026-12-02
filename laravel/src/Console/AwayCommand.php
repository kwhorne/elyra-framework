<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\Away\Away;
use Illuminate\Console\Command;

/**
 * `php artisan elyra:away` (RFC 0105): tells each stand-in whose person's
 * period started, once. `ElyraBackend::away()` schedules it every minute.
 */
class AwayCommand extends Command
{
    protected $signature = 'elyra:away';

    protected $description = 'Tell the stand-ins whose people are away from now';

    public function handle(): int
    {
        $told = Away::tellStarted();
        $this->info("{$told} stand-ins told.");

        return self::SUCCESS;
    }
}
