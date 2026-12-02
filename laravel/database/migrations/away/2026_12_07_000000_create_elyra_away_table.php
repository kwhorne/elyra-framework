<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Away (RFC 0105): a user's period away, and who decides their approvals
 * meanwhile. One a user. Loaded by `ElyraBackend::away()`; `vendor:publish
 * --tag=elyra-away` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_away', function (Blueprint $table) {
            $table->id();
            $table->string('user_id', 100)->unique();
            $table->string('user_name')->nullable();
            // Who decides in their place, as named then.
            $table->string('stand_in', 100);
            $table->string('stand_in_name')->nullable();
            // Unix seconds; no end: until they say they're back.
            $table->unsignedBigInteger('starts_at');
            $table->unsignedBigInteger('ends_at')->nullable();
            $table->text('note')->nullable();
            // When the stand-in was told the period started.
            $table->unsignedBigInteger('told_at')->nullable();
            $table->index('stand_in');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_away');
    }
};
