<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Away\Away;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * Away (RFC 0105): the user's own period and the people they stand in for;
 * someone else's through the `elyra.away-for` gate.
 */
class AwayController
{
    /** GET /elyra/away: `{ away, standing_in_for }`. */
    public static function show(Request $request): array
    {
        $me = (string) $request->user()->getAuthIdentifier();

        return ['away' => Away::period($me), 'standing_in_for' => Away::standingInFor($me)];
    }

    /** PUT /elyra/away: `{ stand_in, starts_at, ends_at, note }` (starts now without `starts_at`). */
    public static function update(Request $request): array
    {
        self::set($request, $request->user());

        return self::show($request);
    }

    /** DELETE /elyra/away: back. */
    public static function destroy(Request $request): array
    {
        Away::back((string) $request->user()->getAuthIdentifier());

        return self::show($request);
    }

    /** PUT /elyra/away/{user}: someone else's period, when the `elyra.away-for` gate lets the user. */
    public static function updateFor(Request $request, string $user): array
    {
        $person = self::person($request, $user);
        self::set($request, $person);

        return ['away' => Away::period($user)];
    }

    /** DELETE /elyra/away/{user}: someone else back. */
    public static function destroyFor(Request $request, string $user): array
    {
        self::person($request, $user);
        Away::back($user);

        return ['away' => null];
    }

    private static function set(Request $request, $user): void
    {
        $data = $request->validate([
            'stand_in' => ['required', 'string', 'max:100'],
            'starts_at' => ['sometimes', 'nullable', 'integer', 'min:0'],
            'ends_at' => ['sometimes', 'nullable', 'integer', 'min:0'],
            'note' => ['sometimes', 'nullable', 'string', 'max:1000'],
        ]);
        Away::set(
            $user,
            (string) $data['stand_in'],
            (int) ($data['starts_at'] ?? time()),
            isset($data['ends_at']) ? (int) $data['ends_at'] : null,
            $data['note'] ?? null,
            $request->user(),
        );
    }

    private static function person(Request $request, string $id)
    {
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $person = $users::find($id);
        abort_unless($person && Gate::forUser($request->user())->allows('elyra.away-for', $person), 403, __('You may not set someone else away.'));

        return $person;
    }
}
