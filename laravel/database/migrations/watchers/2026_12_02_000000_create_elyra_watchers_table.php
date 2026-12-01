<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Who watches a record (RFC 0094), for a model with `ElyraWatchers`.
 * Loaded by `ElyraBackend::watchers()`; `vendor:publish
 * --tag=elyra-watchers` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_watchers', function (Blueprint $table) {
            $table->id();
            // The model's table and the record's key.
            $table->string('model', 100);
            $table->string('record', 100);
            $table->string('user_id', 100);
            // Unix seconds.
            $table->unsignedBigInteger('since');
            $table->unique(['model', 'record', 'user_id']);
            $table->index('user_id');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_watchers');
    }
};
