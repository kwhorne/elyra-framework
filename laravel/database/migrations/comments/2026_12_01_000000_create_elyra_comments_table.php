<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Comments on a record (RFC 0092): the conversation beside its history,
 * for a model with `ElyraComments`. Loaded by `ElyraBackend::comments()`;
 * `vendor:publish --tag=elyra-comments` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_comments', function (Blueprint $table) {
            $table->id();
            // The model's table and the record's key.
            $table->string('model', 100);
            $table->string('record', 100);
            // The record's title when it was posted (RFC 0093).
            $table->string('title')->nullable();
            // Who, as they were named then.
            $table->string('author_id', 100)->nullable();
            $table->string('author_name')->nullable();
            // Plain text; `@[Grace](9)` for a mention.
            $table->text('body');
            $table->json('mentions');
            // Unix seconds.
            $table->unsignedBigInteger('at');
            $table->unsignedBigInteger('edited_at')->nullable();
            $table->index(['model', 'record']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_comments');
    }
};
