<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * A list's saved views on the server (RFC 0076): a user's own, on every
 * machine they sign in on, and the ones shared with the team. Loaded by
 * `ElyraBackend::views()`; `vendor:publish --tag=elyra-views` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_views', function (Blueprint $table) {
            $table->id();
            $table->foreignId('user_id')->constrained()->cascadeOnDelete();
            // The list's name: what the desktop's `persist` says.
            $table->string('list', 100);
            $table->string('name', 100);
            // RFC 0070's view, as the desktop sends it.
            $table->json('definition');
            $table->boolean('shared')->default(false);
            $table->timestamps();
            $table->unique(['user_id', 'list', 'name']);
            $table->index(['list', 'shared']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_views');
    }
};
