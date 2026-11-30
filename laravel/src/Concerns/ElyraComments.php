<?php

namespace Elyra\Backend\Concerns;

/**
 * On a model: its records have comments (RFC 0092), kept in
 * `elyra_comments` (`ElyraBackend::comments()` for its migration) and
 * answered by `Route::elyraComments(['invoices' => Invoice::class])`.
 *
 *     use ElyraComments;
 *
 * A mention notifies the person mentioned (`CommentMentioned`), and each
 * comment posted, edited or deleted is broadcast on the record's private
 * channel, `{resource}.{id}`, where the desktop's `<Comments>` hears it.
 */
trait ElyraComments
{
    /** The title a mention's notification names the record by. */
    public function commentTitle(): string
    {
        foreach (['name', 'title', 'number'] as $column) {
            if (isset($this->attributes[$column]) && $this->attributes[$column] !== '') {
                return (string) $this->attributes[$column];
            }
        }

        return '#'.$this->getKey();
    }
}
