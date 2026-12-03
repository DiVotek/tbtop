<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Illuminate\Database\Eloquent\Model;

/** A promotion-like window for the Datetime round-trip on a non-UTC app. */
class DtEvent extends Model
{
    protected $table = 'dt_events';

    public $timestamps = false;

    protected $guarded = [];

    protected $casts = ['starts_at' => 'immutable_datetime'];
}
