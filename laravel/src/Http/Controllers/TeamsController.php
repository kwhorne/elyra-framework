<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Teams\Teams;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * Teams (RFC 0102): the ones the `elyra.teams` gate lets the user see, and
 * a record taken from its team by one of them.
 */
class TeamsController
{
    /** GET /elyra/teams: `?search=` (20 at most), `?ids[]=` to name them, `?mine=1` the user's own. */
    public static function index(Request $request): array
    {
        $request->validate([
            'search' => ['sometimes', 'nullable', 'string', 'max:100'],
            'ids' => ['sometimes', 'array', 'max:200'],
            'ids.*' => ['string'],
        ]);
        if ($request->boolean('mine')) {
            return Teams::of($request->user());
        }
        $query = Teams::model()::query();
        if ($request->has('ids')) {
            $query->whereKey($request->input('ids'));
        } else {
            $search = trim((string) $request->input('search', ''));
            $like = str_replace(['\\', '%', '_'], ['\\\\', '\\%', '\\_'], $search).'%';
            $query->when($search !== '', fn ($q) => $q->where(fn ($q) => $q->where('name', 'like', $like)->orWhere('name', 'like', '% '.$like)))
                ->orderBy('name')->limit(100);
        }

        return $query->get()
            ->filter(fn ($team) => Gate::allows('elyra.teams', $team))
            ->take($request->has('ids') ? 200 : 20)
            ->map(fn ($team) => Teams::shape($team))
            ->values()
            ->all();
    }

    /**
     * POST /{resource}/{id}/take: the record's person field set to the user,
     * who's in its team, when nobody has it; 409 when someone took it
     * meanwhile. Through the policy's `take`, or its `update`. The record.
     */
    public static function take(Request $request, string $model, string $id)
    {
        $record = $model::query()->whereKey($id)->firstOrFail();
        Gate::authorize('view', $record);
        // The policy's `take` when it has one (a queue's people often may
        // take what they may not otherwise change), else its `update`.
        $policy = Gate::getPolicyFor($record);
        Gate::authorize($policy && method_exists($policy, 'take') ? 'take' : 'update', $record);
        $team = method_exists($record, 'teamFields') ? ($record->teamFields()[0] ?? null) : null;
        $person = method_exists($record, 'assigneeFields') ? ($record->assigneeFields()[0] ?? null) : null;
        abort_if($team === null || $person === null, 404, __('This has no team to take it from.'));
        $user = $request->user();
        abort_unless(Teams::isMember($user, (string) $record->getAttribute($team)), 403, __('Only its team may take it.'));
        abort_unless(in_array($record->getAttribute($person), [null, ''], true), 409, __('Someone took it already.'));
        $record->setAttribute($person, (string) $user->getAuthIdentifier());
        $record->save();

        return $record->fresh();
    }
}
