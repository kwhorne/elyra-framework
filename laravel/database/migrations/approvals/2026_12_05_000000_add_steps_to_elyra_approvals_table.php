<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * An approval in steps (RFC 0101), on an approvals table made by 0.69.0's
 * migration, which didn't have the columns: each row there is a request of
 * one step. A table made since has them already.
 */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasColumn('elyra_approvals', 'steps')) {
            return;
        }
        Schema::table('elyra_approvals', function (Blueprint $table) {
            $table->unsignedBigInteger('chain')->nullable();
            $table->unsignedSmallInteger('step')->default(1);
            $table->unsignedSmallInteger('steps')->default(1);
            $table->json('people')->nullable();
        });
    }

    public function down(): void
    {
        // The columns belong to the table's own migration since 0.70.0.
    }
};
