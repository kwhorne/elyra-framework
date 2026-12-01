<?php

namespace Elyra\Backend\Inbox;

use Elyra\Backend\Approvals\Approvals;
use Elyra\Backend\Reminders\Reminders;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;

/**
 * A user's open work across the models an app names (RFC 0099): the
 * records waiting for their approval (`ElyraApprovals`), the ones assigned
 * to them (`ElyraAssignments`, narrowed by a model's `scopeInbox`), and
 * their reminders that are due and not done; each record through its
 * `view` policy, newest first.
 */
final class Inbox
{
    /** The most items a section lists; its count is of all. */
    public const LIMIT = 50;

    /** The sections, in their order. */
    public const SECTIONS = ['waiting', 'assigned', 'reminders'];

    /**
     * `{ waiting, assigned, reminders, counts }` for `$user` over `$models`
     * (resource => class): each section its first `LIMIT` items, `{ model,
     * record, kind, title, url, since }` (and a reminder's `reminder`).
     */
    public static function of($user, array $models): array
    {
        $out = [];
        $counts = [];
        foreach (self::sections($user, $models) as $section => $items) {
            usort($items, fn ($a, $b) => [$b['since'] ?? 0, $b['record']] <=> [$a['since'] ?? 0, $a['record']]);
            $counts[$section] = count($items);
            $out[$section] = array_slice($items, 0, self::LIMIT);
        }

        return $out + ['counts' => $counts];
    }

    /** `{ waiting, assigned, reminders }`: how many of each `$user` has. */
    public static function counts($user, array $models): array
    {
        return array_map('count', self::sections($user, $models));
    }

    /** Each section's items, unsorted and whole. */
    private static function sections($user, array $models): array
    {
        $me = (string) $user->getAuthIdentifier();
        $sections = array_fill_keys(self::SECTIONS, []);
        $gate = Gate::forUser($user);
        $seen = fn (Model $record) => $gate->allows('view', $record);
        foreach ($models as $resource => $class) {
            $resource = trim($resource, '/');
            $model = new $class;

            // Waiting for my approval (RFC 0097, 0098).
            if (method_exists($model, 'scopeApprovalState')) {
                $since = Approvals::currentRows($model->getTable())
                    ->where('state', 'waiting')->where('asked_of', $me)
                    ->pluck('at', 'record')->all();
                foreach (self::records($class, array_keys($since)) as $record) {
                    if ($seen($record)) {
                        $sections['waiting'][] = self::item($resource, $record, (int) $since[(string) $record->getKey()]);
                    }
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
                foreach ($query->cursor() as $record) {
                    if ($seen($record)) {
                        $at = $record->usesTimestamps() ? $record->{$record->getUpdatedAtColumn()} : null;
                        $sections['assigned'][] = self::item($resource, $record, $at ? $at->getTimestamp() : null);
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
