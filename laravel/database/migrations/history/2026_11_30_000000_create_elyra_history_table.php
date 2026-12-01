<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * A record's history (RFC 0089): a line per create, update, delete and
 * restore of a model with `ElyraHistory`. Loaded by
 * `ElyraBackend::history()`; `vendor:publish --tag=elyra-history` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_history', function (Blueprint $table) {
            $table->id();
            // The model's table and the record's key.
            $table->string('model', 100);
            $table->string('record', 100);
            // The record's title then (RFC 0090), so a deleted one reads.
            $table->string('title')->nullable();
            $table->string('action', 20);
            // `{ field: [before, after] }`.
            $table->json('changes');
            // A person field's ids, named (RFC 0096): `{ id: name }`.
            $table->json('names')->nullable();
            // Who, as they were named then; null for the app itself.
            $table->string('user_id', 100)->nullable();
            $table->string('user_name')->nullable();
            // One id for every row a many-row write changed, and how many.
            $table->string('batch', 36)->nullable();
            $table->unsignedInteger('batch_size')->nullable();
            // The line this one put back (RFC 0091).
            $table->unsignedBigInteger('put_back')->nullable();
            // Unix seconds.
            $table->unsignedBigInteger('at');
            $table->index(['model', 'record']);
            $table->index('at');
            $table->index('batch');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_history');
    }
};
