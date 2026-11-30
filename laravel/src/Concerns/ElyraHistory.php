<?php

namespace Elyra\Backend\Concerns;

use Elyra\Backend\History\History;

/**
 * On a model: keep its history (RFC 0089). Each create, update, delete and
 * restore is a line in `elyra_history` (`ElyraBackend::history()` for its
 * migration): the user, when, and each changed field before and after.
 * The model's `$hidden` fields, `$historyHidden`'s and the timestamps are
 * left out:
 *
 *     use ElyraHistory;
 *
 *     protected $historyHidden = ['api_token'];
 *     protected $historyTitle = 'number'; // a line's name for the record (RFC 0090)
 *
 * `Route::elyraHistory(['invoices' => Invoice::class])` answers the desktop.
 * A write that skips Eloquent's events (`quietly`, a query's `update()`)
 * isn't in it.
 */
trait ElyraHistory
{
    public static function bootElyraHistory(): void
    {
        static::created(fn ($model) => History::record($model, 'created'));
        static::updated(fn ($model) => History::record($model, 'updated'));
        static::deleted(fn ($model) => History::record($model, 'deleted'));
        if (method_exists(static::class, 'restored')) {
            static::restored(fn ($model) => History::record($model, 'restored'));
        }
    }

    /**
     * The attribute a line names the record by (RFC 0090): `$historyTitle`,
     * else a `name`, `title` or `number` column the record has.
     */
    public function historyTitle(): ?string
    {
        if (property_exists($this, 'historyTitle')) {
            return $this->historyTitle;
        }
        foreach (['name', 'title', 'number'] as $column) {
            if (array_key_exists($column, $this->getAttributes())) {
                return $column;
            }
        }

        return null;
    }

    /** The fields left out besides `$hidden` and the timestamps. */
    public function historyHidden(): array
    {
        return property_exists($this, 'historyHidden') ? (array) $this->historyHidden : [];
    }
}
