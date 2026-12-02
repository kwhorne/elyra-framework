<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * For whom an approval was decided (RFC 0105): the person away, when their
 * stand-in decided it; on an approvals table made before the columns. A
 * table made since has them already.
 */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasColumn('elyra_approvals', 'decided_for')) {
            return;
        }
        Schema::table('elyra_approvals', function (Blueprint $table) {
            $table->string('decided_for', 100)->nullable();
            $table->string('decided_for_name')->nullable();
        });
    }

    public function down(): void
    {
        // The columns belong to the table's own migration since 0.71.0.
    }
};
