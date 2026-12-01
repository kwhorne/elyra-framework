<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * The package's own teams (RFC 0102), for an app without teams of its own:
 * `ElyraBackend::teams()` with no model.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_teams', function (Blueprint $table) {
            $table->id();
            $table->string('name');
            $table->timestamps();
        });
        Schema::create('elyra_team_user', function (Blueprint $table) {
            $table->foreignId('team_id')->constrained('elyra_teams')->cascadeOnDelete();
            $table->string('user_id', 100);
            $table->primary(['team_id', 'user_id']);
            $table->index('user_id');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_team_user');
        Schema::dropIfExists('elyra_teams');
    }
};
