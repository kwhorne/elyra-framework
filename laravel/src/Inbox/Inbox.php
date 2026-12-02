<?php

namespace Elyra\Backend\Inbox;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Due\Due;
use Elyra\Backend\Escalations\Escalations;
use Elyra\Backend\Reminders\Reminders;
use Elyra\Backend\Stages\Stages;
use Elyra\Backend\Teams\Teams;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;

/**
 * A user's open work across the models an app names (RFC 0099): the
 * records waiting for their approval (`ElyraApprovals`), the ones assigned
 * to them (`ElyraAssignments`, narrowed by a model's `scopeInbox`), the
 * ones given to a team of theirs and taken by nobody (RFC 0102), and
 * their reminders that are due and not done, and what waited too long and
 * was escalated to them (RFC 0109); each record through its `view`
 * policy, newest first.
 */
final class Inbox
{
    /** The most items a section lists; its count is of all. */
    public const LIMIT = 50;

    /** The sections, in their order. */
    public const SECTIONS = ['waiting', 'escalated', 'assigned', 'team', 'reminders'];

    /**
     * `{ waiting, assigned, reminders, counts }` for `$user` over `$models`
     * (resource => class): each section its first `LIMIT` items, `{ model,
     * record, kind, title, url, since }` (and a reminder's `reminder`).
     * Due by (RFC 0106): an assigned or team item of a model with a due
     * field has `due` and `overdue`, and those sections put what's due
     * first, soonest (so overdue) first; `overdue` is how many of the
     * user's own are, and `now` the server's clock. An escalated item (RFC
     * 0109) has `why` (`due`, `approval` or `stale`, RFC 0111), `late`
     * (when it was due, asked or entered its stage; a stuck one's `stage`
     * too) and `holder` (`{ id, name, team }` who has it or decides it,
     * or null), the longest late first.
     */
    public static function of($user, array $models): array
    {
        $out = [];
        $counts = [];
        $now = time();
        $overdue = 0;
        foreach (self::sections($user, $models, $now) as $section => $items) {
            usort($items, fn ($a, $b) => [$b['since'] ?? 0, $b['record']] <=> [$a['since'] ?? 0, $a['record']]);
            if (in_array($section, ['assigned', 'team'], true)) {
                // Stable: the newest first stays among the same due, and the undated.
                $dated = array_values(array_filter($items, fn ($i) => isset($i['due'])));
                $undated = array_values(array_filter($items, fn ($i) => ! isset($i['due'])));
                usort($dated, fn ($a, $b) => $a['due'] <=> $b['due']);
                $items = [...$dated, ...$undated];
            }
            if ($section === 'escalated') {
                usort($items, fn ($a, $b) => [$a['late'], $a['record']] <=> [$b['late'], $b['record']]);
            }
            if ($section === 'assigned') {
                $overdue = count(array_filter($items, fn ($i) => $i['overdue'] ?? false));
            }
            $counts[$section] = count($items);
            $out[$section] = array_slice($items, 0, self::LIMIT);
        }

        // Not in `counts`: the navigation's count adds those up.
        return $out + ['counts' => $counts, 'overdue' => $overdue, 'now' => $now];
    }

    /** `{ waiting, assigned, reminders }`: how many of each `$user` has. */
    public static function counts($user, array $models): array
    {
        return array_map('count', self::sections($user, $models, time()));
    }

    /** Each section's items, unsorted and whole. */
    private static function sections($user, array $models, int $now): array
    {
        $me = (string) $user->getAuthIdentifier();
        $sections = array_fill_keys(self::SECTIONS, []);
        $gate = Gate::forUser($user);
        $seen = fn (Model $record) => $gate->allows('view', $record);
        // The user's teams (RFC 0102): an approval asked of one, a record given to one.
        $teams = Teams::of($user);
        $teamIds = array_column($teams, 'id');
        $teamNames = array_column($teams, 'name', 'id');
        // And the people away the user stands in for (RFC 0105).
        $askedOf = Approvals::askedOfKeys($me);
        foreach ($models as $resource => $class) {
            $resource = trim($resource, '/');
            $model = new $class;

            // Waiting for my approval (RFC 0097, 0098).
            if (method_exists($model, 'scopeApprovalState')) {
                $rows = Approvals::currentRows($model->getTable())
                    ->where('state', 'waiting')->whereIn('asked_of', $askedOf)->where('asked_by', '!=', $me)
                    ->get(['record', 'at', 'asked_of', 'asked_of_name'])->keyBy(fn ($r) => (string) $r->record);
                foreach (self::records($class, $rows->keys()->all()) as $record) {
                    if ($seen($record)) {
                        $row = $rows[(string) $record->getKey()];
                        $of = (string) $row->asked_of;
                        // Asked of someone away the user stands in for (RFC 0105): for whom.
                        $for = $of !== $me && ! str_starts_with($of, 'team:') ? ['for' => ['id' => $of, 'name' => (string) $row->asked_of_name]] : [];
                        $sections['waiting'][] = self::item($resource, $record, (int) $row->at) + $for;
                    }
                }
            }

            // Escalated to me (RFC 0109): what waited too long, while it's still late.
            foreach (Escalations::of($me, $class, $now) as $late) {
                if ($seen($late['record'])) {
                    $sections['escalated'][] = self::item($resource, $late['record'], $late['at'])
                        + ['why' => $late['why'], 'late' => $late['late'], 'holder' => $late['holder']]
                        + ($late['why'] === 'due' ? self::due($late['record'], $now) : [])
                        // Stuck in a stage (RFC 0111): which, since `late`.
                        + (isset($late['stage']) ? ['stage' => $late['stage']] : []);
                }
            }

            // Assigned to me (RFC 0096), as the model narrows it.
            $fields = method_exists($model, 'assigneeFields') ? $model->assigneeFields() : [];
            if ($fields) {
                $query = $class::query()->where(function ($q) use ($fields, $me) {
                    foreach ($fields as $field) {
                        $q->orWhere($field, $me);
                    }
                });
                if (method_exists($model, 'scopeInbox')) {
                    $query->inbox();
                }
                // RFC 0107: a record in a closed stage is done.
                Stages::open($query);
                foreach ($query->cursor() as $record) {
                    if ($seen($record)) {
                        $at = $record->usesTimestamps() ? $record->{$record->getUpdatedAtColumn()} : null;
                        $sections['assigned'][] = self::item($resource, $record, $at ? $at->getTimestamp() : null) + self::due($record, $now);
                    }
                }
            }

            // For my teams (RFC 0102): given to one of them, taken by nobody yet.
            $teamFields = method_exists($model, 'teamFields') ? $model->teamFields() : [];
            if ($teamFields && $fields && $teamIds) {
                $person = $fields[0];
                $query = $class::query()
                    ->where(function ($q) use ($teamFields, $teamIds) {
                        foreach ($teamFields as $field) {
                            $q->orWhereIn($field, $teamIds);
                        }
                    })
                    ->where(fn ($q) => $q->whereNull($person)->orWhere($person, ''));
                if (method_exists($model, 'scopeInbox')) {
                    $query->inbox();
                }
                // RFC 0107: a record in a closed stage is done.
                Stages::open($query);
                foreach ($query->cursor() as $record) {
                    if ($seen($record)) {
                        $at = $record->usesTimestamps() ? $record->{$record->getUpdatedAtColumn()} : null;
                        $team = (string) $record->getAttribute($teamFields[0]);
                        $sections['team'][] = self::item($resource, $record, $at ? $at->getTimestamp() : null)
                            + ['team' => ['id' => $team, 'name' => $teamNames[$team] ?? '#'.$team]] + self::due($record, $now);
                    }
                }
            }
        }

        // My reminders that are due and not done (RFC 0095), on records I may see.
        if (Schema::hasTable(Reminders::TABLE)) {
            $resources = array_map(fn ($r) => trim($r, '/'), array_keys($models));
            $due = DB::table(Reminders::TABLE)
                ->where('user_id', $me)->whereNull('done_at')->where('at', '<=', time())
                ->whereIn('model', $resources)
                ->get();
            $classes = array_combine($resources, array_values($models));
            foreach ($due->groupBy('model') as $resource => $rows) {
                $records = self::records($classes[$resource], $rows->pluck('record')->all())
                    ->keyBy(fn ($r) => (string) $r->getKey());
                foreach ($rows as $row) {
                    $record = $records[(string) $row->record] ?? null;
                    if ($record && $seen($record)) {
                        $sections['reminders'][] = self::item($resource, $record, (int) $row->at) + [
                            'reminder' => ['id' => (int) $row->id, 'at' => (int) $row->at, 'note' => (string) $row->note],
                        ];
                    }
                }
            }
        }

        return $sections;
    }

    /** A record's `{ due, overdue }` (RFC 0106), or nothing without a date. */
    private static function due(Model $record, int $now): array
    {
        $due = Due::at($record);

        return $due === null ? [] : ['due' => $due, 'overdue' => $now >= $due];
    }

    /** `$class`'s records with these keys. */
    private static function records(string $class, array $keys)
    {
        return $keys ? $class::query()->whereKey($keys)->get() : collect();
    }

    private static function item(string $resource, Model $record, ?int $since): array
    {
        return [
            'model' => $resource,
            'record' => (string) $record->getKey(),
            'kind' => self::kindOf($record),
            'title' => self::titleOf($record),
            'url' => '/'.$resource.'/'.$record->getKey(),
            'since' => $since,
        ];
    }

    /** What one record of the model is called: "invoice". */
    private static function kindOf(Model $record): string
    {
        foreach (['assignedName', 'approvalName'] as $method) {
            if (method_exists($record, $method)) {
                return $record->{$method}();
            }
        }

        return Str::lower(Str::snake(class_basename($record), ' '));
    }

    /** The title a notice names the record by. */
    private static function titleOf(Model $record): string
    {
        foreach (['assignedTitle', 'approvalTitle', 'reminderTitle', 'watchedTitle', 'commentTitle'] as $method) {
            if (method_exists($record, $method)) {
                return (string) $record->{$method}();
            }
        }
        foreach (['name', 'title', 'number'] as $column) {
            if (isset($record->getAttributes()[$column]) && $record->getAttributes()[$column] !== '') {
                return (string) $record->getAttributes()[$column];
            }
        }

        return '#'.$record->getKey();
    }
}
