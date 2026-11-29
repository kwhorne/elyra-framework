<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Events\ViewsChanged;
use Elyra\Backend\Views\ElyraView;
use Illuminate\Http\Request;
use Illuminate\Routing\Controller;
use Illuminate\Validation\ValidationException;

/**
 * A list's saved views (RFC 0076): the user's own, on every machine, and
 * the team's shared ones. A user changes their own; a shared one is changed
 * by its owner, or by a user who may share (`elyra.views.share`).
 */
class ViewsController extends Controller
{
    /** What a view's definition may hold: RFC 0070's keys, and RFC 0074's group. */
    private const KEYS = ['filters', 'search', 'sort', 'direction', 'group', 'columns'];

    /** The most a definition may be, as JSON. */
    private const MAX_BYTES = 16384;

    public function index(Request $request)
    {
        $list = $this->list($request->query('list'));
        $user = $request->user();

        return [
            'data' => ElyraView::query()->with('user')->visibleTo($user, $list)->orderBy('name')->get()
                ->map(fn (ElyraView $view) => $view->toDesktop($user))->values(),
            'can_share' => ElyraView::mayShare($user),
        ];
    }

    public function store(Request $request)
    {
        $user = $request->user();
        $list = $this->list($request->input('list'));
        $name = $this->name($request->input('name'));
        $shared = $request->boolean('shared');
        if ($shared && ! ElyraView::mayShare($user)) {
            abort(403, 'You may not share views.');
        }
        $this->unique($user, $list, $name, $shared);
        $view = ElyraView::create([
            'user_id' => $user->getKey(),
            'list' => $list,
            'name' => $name,
            'definition' => $this->definition($request->input('definition')),
            'shared' => $shared,
        ]);
        broadcast(new ViewsChanged($user, $list))->toOthers();

        return response()->json($view->load('user')->toDesktop($user), 201);
    }

    public function update(Request $request, string $id)
    {
        $user = $request->user();
        $view = $this->editable($request, $id);
        $changes = [];
        if ($request->has('name')) {
            $changes['name'] = $this->name($request->input('name'));
        }
        if ($request->has('definition')) {
            $changes['definition'] = $this->definition($request->input('definition'));
        }
        if ($request->has('shared')) {
            $shared = $request->boolean('shared');
            if ($shared !== $view->shared && ! ElyraView::mayShare($user)) {
                abort(403, 'You may not share views.');
            }
            $changes['shared'] = $shared;
        }
        $name = $changes['name'] ?? $view->name;
        $shared = $changes['shared'] ?? $view->shared;
        if ($name !== $view->name || $shared !== $view->shared) {
            $this->unique($view->user ?? $user, $view->list, $name, $shared, $view->id);
        }
        $view->update($changes);
        broadcast(new ViewsChanged($user, $view->list))->toOthers();

        return $view->load('user')->toDesktop($user);
    }

    public function destroy(Request $request, string $id)
    {
        $user = $request->user();
        $view = $this->editable($request, $id);
        $list = $view->list;
        $view->delete();
        broadcast(new ViewsChanged($user, $list))->toOthers();

        return response()->noContent();
    }

    /** The view by its id, if the user sees it (else 404) and may change it (else 403). */
    private function editable(Request $request, string $id): ElyraView
    {
        $user = $request->user();
        $view = ElyraView::query()->with('user')->whereKey($id)
            ->where(fn ($q) => $q->where('user_id', $user->getKey())->orWhere('shared', true))
            ->firstOrFail();
        if (! $view->editableBy($user)) {
            abort(403, 'This view is someone else\'s.');
        }

        return $view;
    }

    private function list(mixed $list): string
    {
        if (! is_string($list) || trim($list) === '' || mb_strlen($list) > 100) {
            throw ValidationException::withMessages(['list' => 'The list is required.']);
        }

        return trim($list);
    }

    private function name(mixed $name): string
    {
        if (! is_string($name) || trim($name) === '' || mb_strlen(trim($name)) > 100) {
            throw ValidationException::withMessages(['name' => 'A view needs a name of at most 100 characters.']);
        }

        return trim($name);
    }

    /** A view's own keys, as the desktop sent them: at most 16 KB, never read here. */
    private function definition(mixed $definition): array
    {
        if (! is_array($definition) || ($definition !== [] && array_is_list($definition))) {
            throw ValidationException::withMessages(['definition' => 'A view is an object.']);
        }
        $kept = array_intersect_key($definition, array_flip(self::KEYS));
        if (strlen(json_encode($kept)) > self::MAX_BYTES) {
            throw ValidationException::withMessages(['definition' => 'The view is too large.']);
        }

        return $kept;
    }

    /** A name is the user's once per list, and a shared one is the team's once per list. */
    private function unique($owner, string $list, string $name, bool $shared, ?int $except = null): void
    {
        $taken = ElyraView::query()->where('list', $list)->where('name', $name)
            ->when($except, fn ($q) => $q->whereKeyNot($except))
            ->where(function ($q) use ($owner, $shared) {
                $q->where('user_id', $owner->getKey());
                if ($shared) {
                    $q->orWhere('shared', true);
                }
            })
            ->exists();
        if ($taken) {
            throw ValidationException::withMessages(['name' => 'A view of this list has that name.']);
        }
    }
}
