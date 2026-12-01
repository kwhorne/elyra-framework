<?php

namespace Elyra\Backend\Lists;

use Illuminate\Pagination\LengthAwarePaginator;

/**
 * Laravel's paginator, with the list's totals beside `data` (RFC 0071):
 * what an Elyra `Table` reads for its foot; and a grouped list's `groups`
 * (RFC 0074), each group on the page with its count and totals; and, for a
 * list with an `approval` filter, `approvals`: each row's current approval
 * by its key (RFC 0098). Under an API Resource collection they're in
 * `meta`, which the desktop reads too.
 */
class ElyraPaginator extends LengthAwarePaginator
{
    public function __construct($items, $total, $perPage, $currentPage = null, array $options = [], private ?array $totals = null, private ?array $groups = null, private ?array $approvals = null)
    {
        parent::__construct($items, $total, $perPage, $currentPage, $options);
    }

    /** The totals by column, or null when the list asked for none. */
    public function totals(): ?array
    {
        return $this->totals;
    }

    /** The groups on the page, each with its count and totals (RFC 0074), or null when not grouped. */
    public function groups(): ?array
    {
        return $this->groups;
    }

    /** Each row's current approval by its key (RFC 0098), or null when the list doesn't filter by approval. */
    public function approvals(): ?array
    {
        return $this->approvals;
    }

    public function toArray(): array
    {
        $array = parent::toArray();
        if ($this->totals !== null) {
            $array['totals'] = $this->totals;
        }
        if ($this->groups !== null) {
            // An empty group set is an object in JSON, as the desktop reads it.
            $array['groups'] = (object) $this->groups;
        }
        if ($this->approvals !== null) {
            $array['approvals'] = (object) $this->approvals;
        }

        return $array;
    }
}
