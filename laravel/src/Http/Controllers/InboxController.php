<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Inbox\Inbox;
use Illuminate\Http\Request;

/**
 * The signed-in user's inbox (RFC 0099): what waits for their approval,
 * what's assigned to them and their reminders that are due, across the
 * models `Route::elyraInbox()` names, each through its `view` policy.
 */
class InboxController
{
    /** GET /elyra/inbox: `{ waiting, assigned, reminders, counts }`. */
    public static function index(Request $request, array $models): array
    {
        return Inbox::of($request->user(), $models);
    }

    /** GET /elyra/inbox/counts: `{ waiting, assigned, reminders }`. */
    public static function counts(Request $request, array $models): array
    {
        return Inbox::counts($request->user(), $models);
    }
}
