<?php

namespace Elyra\Backend\Reminders;

use Elyra\Backend\Notifications\ReminderDue;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

/**
 * Reminders on records (RFC 0095), in `elyra_reminders`, each its user's
 * own, in the shape the desktop's `Reminder` reads.
 */
final class Reminders
{
    /** The table the reminders are kept in (the package's migration). */
    public const TABLE = 'elyra_reminders';

    /** The longest note, in characters. */
    public const MAX_NOTE = 1000;

    /** Remind `$user` of `$record` (the resource `$resource`) at `$at`, with `$note`. */
    public static function set(string $resource, Model $record, int $at, ?string $note, $user): array
    {
        $note = trim((string) $note);
        if ($at <= 0) {
            throw ValidationException::withMessages(['at' => [__('A reminder needs a time.')]]);
        }
        if (mb_strlen($note) > self::MAX_NOTE) {
            throw ValidationException::withMessages(['note' => [__("A reminder's note is at most :max characters.", ['max' => self::MAX_NOTE])]]);
        }
        $title = method_exists($record, 'reminderTitle') ? $record->reminderTitle() : '#'.$record->getKey();
        $id = DB::table(self::TABLE)->insertGetId([
            'model' => trim($resource, '/'),
            'record' => (string) $record->getKey(),
            'type' => get_class($record),
            'title' => mb_substr($title, 0, 255),
            'user_id' => (string) $user->getAuthIdentifier(),
            'at' => $at,
            'note' => $note,
        ]);

        return self::shape(DB::table(self::TABLE)->find($id));
    }

    /** `$user`'s open reminders on a record, soonest first. */
    public static function ofRecord(string $resource, string $record, $user): array
    {
        return self::mineQuery($user)
            ->where('model', trim($resource, '/'))
            ->where('record', $record)
            ->whereNull('done_at')
            ->orderBy('at')->orderBy('id')
            ->get()->map(fn ($row) => self::shape($row))->all();
    }

    /** `$user`'s reminders: the open ones soonest first, then (with `$done`) the done ones, latest first. */
    public static function mine($user, bool $done = false, int $limit = 200): array
    {
        return self::mineQuery($user)
            ->when(! $done, fn ($q) => $q->whereNull('done_at'))
            ->orderByRaw('CASE WHEN done_at IS NULL THEN 0 ELSE 1 END')
            ->orderByRaw('CASE WHEN done_at IS NULL THEN at ELSE 0 - done_at END')
            ->orderBy('id')
            ->limit($limit)
            ->get()->map(fn ($row) => self::shape($row))->all();
    }

    /** `$user`'s reminder `$id`, or null. */
    public static function own(int $id, $user): ?array
    {
        $row = self::mineQuery($user)->where('id', $id)->first();

        return $row ? self::shape($row) : null;
    }

    /** Mark it done. */
    public static function done(int $id): void
    {
        DB::table(self::TABLE)->where('id', $id)->update(['done_at' => time()]);
    }

    /** Move it to `$at`: open again, to be told again then. */
    public static function snooze(int $id, int $at): void
    {
        if ($at <= 0) {
            throw ValidationException::withMessages(['at' => [__('A reminder needs a time.')]]);
        }
        DB::table(self::TABLE)->where('id', $id)->update(['at' => $at, 'done_at' => null, 'told_at' => null]);
    }

    public static function delete(int $id): void
    {
        DB::table(self::TABLE)->where('id', $id)->delete();
    }

    /**
     * Tell each reminder due by `$now` and not yet told: its user gets
     * `ReminderDue`, linked to the record, or to the reminders when the
     * record is gone. How many were told.
     */
    public static function tellDue(int $now): int
    {
        $users = config('auth.providers.users.model', 'App\\Models\\User');
        $told = 0;
        $due = DB::table(self::TABLE)
            ->where('at', '<=', $now)->whereNull('done_at')->whereNull('told_at')
            ->orderBy('at')->orderBy('id')->limit(500)->get();
        foreach ($due as $row) {
            // Told, or there's no one to tell: either way, not again.
            DB::table(self::TABLE)->where('id', $row->id)->update(['told_at' => time()]);
            $user = $users::find($row->user_id);
            if (! $user) {
                continue;
            }
            $gone = ! ($row->type && class_exists($row->type)
                && $row->type::query()->whereKey($row->record)->exists());
            try {
                $user->notify(new ReminderDue(self::shape($row), $gone));
                $told++;
            } catch (\Throwable $e) {
                report($e);
            }
        }

        return $told;
    }

    private static function mineQuery($user)
    {
        return DB::table(self::TABLE)->where('user_id', (string) $user->getAuthIdentifier());
    }

    private static function shape(object $row): array
    {
        return [
            'id' => (int) $row->id,
            'model' => $row->model,
            'record' => $row->record,
            'title' => $row->title,
            'at' => (int) $row->at,
            'note' => (string) $row->note,
            'done_at' => $row->done_at === null ? null : (int) $row->done_at,
            'told_at' => $row->told_at === null ? null : (int) $row->told_at,
        ];
    }
}
