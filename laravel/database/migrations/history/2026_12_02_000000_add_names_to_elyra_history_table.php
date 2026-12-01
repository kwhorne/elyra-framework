<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * A person field's ids, named (RFC 0096), on a history table made by
 * 0.67.0's migration, which didn't have the column. A table made since
 * has it already.
 */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasColumn('elyra_history', 'names')) {
            return;
        }
        Schema::table('elyra_history', function (Blueprint $table) {
            $table->json('names')->nullable()->after('changes');
        });
    }

    public function down(): void
    {
        // The column belongs to the table's own migration since 0.68.0.
    }
};
