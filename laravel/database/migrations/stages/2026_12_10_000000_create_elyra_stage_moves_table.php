<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Time in stage (RFC 0110): each move of a record from one stage to the
 * next, a new record's first stage (`from` null) included, so how long
 * it sat in each can be read. Loaded by `ElyraBackend::stages()`.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_stage_moves', function (Blueprint $table) {
            $table->id();
            $table->string('model', 100);
            $table->string('record', 100);
            $table->string('from', 100)->nullable();
            $table->string('to', 100);
            $table->unsignedBigInteger('at');
            $table->string('by_id', 100)->nullable();
            $table->string('by_name')->nullable();
            $table->index(['model', 'record', 'id']);
            $table->index(['model', 'at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_stage_moves');
    }
};
