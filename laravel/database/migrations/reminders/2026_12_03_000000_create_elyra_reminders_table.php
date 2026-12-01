<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * A reminder on a record (RFC 0095), each its user's own, for a model with
 * `ElyraReminders`. Loaded by `ElyraBackend::reminders()`; `vendor:publish
 * --tag=elyra-reminders` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_reminders', function (Blueprint $table) {
            $table->id();
            // The resource, as the routes name it, and the record's key.
            $table->string('model', 100);
            $table->string('record', 100);
            // The model's class: whether the record is still there.
            $table->string('type')->nullable();
            // The record's title when it was set.
            $table->string('title')->nullable();
            $table->string('user_id', 100);
            // Unix seconds.
            $table->unsignedBigInteger('at');
            $table->text('note');
            $table->unsignedBigInteger('done_at')->nullable();
            $table->unsignedBigInteger('told_at')->nullable();
            $table->index(['user_id', 'done_at', 'at']);
            $table->index(['at', 'done_at', 'told_at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_reminders');
    }
};
