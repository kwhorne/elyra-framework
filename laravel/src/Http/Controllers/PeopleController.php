<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Away\Away;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Gate;

/**
 * The people a record may be assigned to (RFC 0096): the users the
 * `elyra.people` gate lets the signed-in user see, by name or email.
 */
class PeopleController
{
    /** GET /elyra/people: `?search=` (20 at most), or `?ids[]=` to name them. */
    public static function index(Request $request): array
    {
        $request->validate([
            'search' => ['sometimes', 'nullable', 'string', 'max:100'],
            'ids' => ['sometimes', 'array', 'max:200'],
            'ids.*' => ['string'],
        ]);
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $query = $users::query();
        if ($request->has('ids')) {
            $query->whereKey($request->input('ids'));
        } else {
            $search = trim((string) $request->input('search', ''));
            $like = str_replace(['\\', '%', '_'], ['\\\\', '\\%', '\\_'], $search).'%';
            $query->when($search !== '', fn ($q) => $q->where(fn ($q) => $q->where('name', 'like', $like)
                ->orWhere('name', 'like', '% '.$like)->orWhere('email', 'like', $like)))
                ->orderBy('name')
                ->limit(100);
        }

        $people = $query->get()
            ->filter(fn ($person) => Gate::allows('elyra.people', $person))
            ->take($request->has('ids') ? 200 : 20)
            ->map(fn ($u) => ['id' => (string) $u->getAuthIdentifier(), 'name' => (string) ($u->name ?? $u->email)])
            ->values();
        // Who's away now (RFC 0105), so whoever picks sees it before choosing.
        $away = Away::ofMany($people->pluck('id')->all());

        return $people->map(fn ($p) => isset($away[$p['id']])
            ? $p + ['away' => ['until' => $away[$p['id']]['until'], 'stand_in' => $away[$p['id']]['stand_in']]]
            : $p)->all();
    }
}
