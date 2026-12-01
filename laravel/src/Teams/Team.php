<?php

namespace Elyra\Backend\Teams;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsToMany;

/**
 * The package's own team (RFC 0102), for an app that has none: a name and
 * its people, in `elyra_teams` and `elyra_team_user`.
 */
class Team extends Model
{
    protected $table = 'elyra_teams';

    protected $fillable = ['name'];

    public function users(): BelongsToMany
    {
        return $this->belongsToMany(config('auth.providers.users.model', 'App\\Models\\User'), 'elyra_team_user', 'team_id', 'user_id');
    }
}
