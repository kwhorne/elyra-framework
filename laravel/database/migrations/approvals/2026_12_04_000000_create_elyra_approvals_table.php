<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Approvals (RFC 0097): a record sent to someone to approve, for a model
 * with `ElyraApprovals`. A record's current approval is its newest row.
 * Loaded by `ElyraBackend::approvals()`; `vendor:publish
 * --tag=elyra-approvals` copies it.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('elyra_approvals', function (Blueprint $table) {
            $table->id();
            // The model's table and the record's key.
            $table->string('model', 100);
            $table->string('record', 100);
            // Who asked, and who's asked, as they were named then.
            $table->string('asked_by', 100);
            $table->string('asked_by_name')->nullable();
            $table->string('asked_of', 100);
            $table->string('asked_of_name')->nullable();
            $table->text('note')->nullable();
            // `waiting`, `approved`, `declined` or `withdrawn`.
            $table->string('state', 20);
            $table->text('reason')->nullable();
            // Unix seconds.
            $table->unsignedBigInteger('at');
            $table->unsignedBigInteger('decided_at')->nullable();
            // An approval in steps (RFC 0101): its request (the first step's
            // id), this row's step of how many, and everyone in it, in order.
            $table->unsignedBigInteger('chain')->nullable();
            $table->unsignedSmallInteger('step')->default(1);
            $table->unsignedSmallInteger('steps')->default(1);
            $table->json('people')->nullable();
            // Who decided it: the person asked, or one of the team asked (RFC 0102).
            $table->string('decided_by', 100)->nullable();
            $table->string('decided_by_name')->nullable();
            // For whom: the person away, when their stand-in decided it (RFC 0105).
            $table->string('decided_for', 100)->nullable();
            $table->string('decided_for_name')->nullable();
            $table->index(['model', 'record']);
            $table->index(['asked_of', 'state']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('elyra_approvals');
    }
};
