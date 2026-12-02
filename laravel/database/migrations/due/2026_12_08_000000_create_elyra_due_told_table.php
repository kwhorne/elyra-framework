<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Due by (RFC 0106): who was told a record is due soon or overdue, for
 * which due date, so each is told once. A moved date or another person
 * tells again. Loaded by `ElyraBackend::due()`; `vendor:publish
 * --tag=elyra-due` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_due_told', function (Blueprint $table) {
            $table->id();
            $table->string('model', 100);
            $table->string('record', 100);
            // `soon` (the morning before) or `overdue`.
            $table->string('kind', 20);
            // The moment it was due, in Unix seconds, when told.
            $table->unsignedBigInteger('due');
            $table->string('user_id', 100);
            $table->unsignedBigInteger('at');
            $table->unique(['model', 'record', 'kind', 'due', 'user_id']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_due_told');
    }
};
