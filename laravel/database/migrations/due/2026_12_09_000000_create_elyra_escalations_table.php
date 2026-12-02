<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Escalation (RFC 0109): who was told a record waited too long, why
 * (`due` or `approval`) and for which due date or request, so each is
 * told once. A moved date or a new request tells again. Loaded by
 * `ElyraBackend::due()`, with `elyra_due_told`.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_escalations', function (Blueprint $table) {
            $table->id();
            $table->string('model', 100);
            $table->string('record', 100);
            $table->string('why', 20);
            // The moment it was due, or the approval's id.
            $table->unsignedBigInteger('key');
            $table->string('user_id', 100);
            $table->unsignedBigInteger('at');
            $table->unique(['model', 'record', 'why', 'key', 'user_id']);
            $table->index(['user_id', 'model']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_escalations');
    }
};
