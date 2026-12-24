<?php

namespace Elyra\Backend\Events;

use Illuminate\Contracts\Auth\Authenticatable;

/**
 * A user's assistant asked Claude through Route::elyraAssistant() (RFC 0011):
 * listen to keep a record of who used how much. It carries no prompt or
 * answer, which may be personal data.
 *
 * $inputTokens is the whole prompt. The two cache counts are parts of it,
 * which cost less (read) or a little more (written) than the rest.
 */
class AssistantUsed
{
    public function __construct(
        public Authenticatable $user,
        public string $model,
        public int $inputTokens,
        public int $outputTokens,
        public int $cacheReadTokens = 0,
        public int $cacheWriteTokens = 0,
    ) {}
}
