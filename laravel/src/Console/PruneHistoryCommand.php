<?php

namespace Elyra\Backend\Console;

use Elyra\Backend\History\History;
use Illuminate\Console\Command;

/**
 * `php artisan elyra:history:prune --days=365` (RFC 0089): history is kept
 * until pruned; an app that must not keep it forever schedules this.
 */
class PruneHistoryCommand extends Command
{
    protected $signature = 'elyra:history:prune {--days= : Take away the lines older than this many days}';

    protected $description = "Take away a record's history older than --days";

    public function handle(): int
    {
        $days = $this->option('days');
        if (! is_numeric($days) || (int) $days < 0) {
            $this->error('Say how old with --days, e.g. --days=365.');

            return self::INVALID;
        }
        $gone = History::prune((int) $days * 86400);
        $this->info("{$gone} lines taken away.");

        return self::SUCCESS;
    }
}
