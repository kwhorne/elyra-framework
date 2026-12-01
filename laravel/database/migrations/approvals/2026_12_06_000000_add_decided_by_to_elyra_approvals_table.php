<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Who decided an approval (RFC 0102): the person asked, or one of the team
 * asked; on an approvals table made before the columns. A table made since
 * has them already.
 */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasColumn('elyra_approvals', 'decided_by')) {
            return;
        }
        Schema::table('elyra_approvals', function (Blueprint $table) {
            $table->string('decided_by', 100)->nullable();
            $table->string('decided_by_name')->nullable();
        });
    }

    public function down(): void
    {
        // The columns belong to the table's own migration since 0.70.0.
    }
};
