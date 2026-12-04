<?php

use Carbon\CarbonImmutable;
use Illuminate\Support\Facades\Schema;
use Tbtop\Admin\Dsl\DatetimeInput;
use Tbtop\Admin\Dsl\Fields\Datetime;
use Tbtop\Admin\Tests\ActionSkipValidationHttpTestCase;
use Tbtop\Admin\Tests\Fixtures\DatetimeInputPage;
use Tbtop\Admin\Tests\Fixtures\DtEvent;

uses(ActionSkipValidationHttpTestCase::class);

// With app.timezone = UTC the bug is invisible: run every case east of UTC.
beforeEach(function (): void {
    $this->previousZone = date_default_timezone_get();
    config(['app.timezone' => 'Europe/Kyiv']);
    date_default_timezone_set('Europe/Kyiv');
    Schema::create('dt_events', function ($table): void {
        $table->id();
        $table->dateTime('starts_at')->nullable();
    });
    DtEvent::query()->create(['starts_at' => null]);
    DatetimeInputPage::$submitted = null;
    DatetimeInputPage::$actionForm = null;
});

afterEach(function (): void {
    date_default_timezone_set($this->previousZone);
});

it('shares the app timezone, the zone the datetime field shows and reads', function (): void {
    $this->get('/admin/datetime-input', ['X-Inertia' => 'true'])
        ->assertOk()
        ->assertJsonPath('props.tbtop.timezone', 'Europe/Kyiv');
});

it('stores the instant the user picked as app-timezone wall clock', function (): void {
    // 10:00 picked in Europe/Kyiv (UTC+2 in December), as DateTimeForm submits it.
    $this->from('/admin/datetime-input')
        ->post('/admin/datetime-input/forms/event', ['starts_at' => '2026-12-01T08:00:00.000Z'])
        ->assertSessionHasNoErrors();

    expect(DatetimeInputPage::$submitted['starts_at'])->toBe('2026-12-01 10:00:00')
        ->and(DtEvent::query()->toBase()->value('starts_at'))->toBe('2026-12-01 10:00:00');
});

it('round-trips: the record ships the same instant back to the form', function (): void {
    $this->from('/admin/datetime-input')
        ->post('/admin/datetime-input/forms/event', ['starts_at' => '2026-12-01T08:00:00.000Z']);

    $shipped = $this->get('/admin/datetime-input', ['X-Inertia' => 'true'])->json('props.data.event.starts_at');

    // The client reads this instant in the browser's zone: 10:00 in Kyiv.
    expect(CarbonImmutable::parse($shipped)->setTimezone('Europe/Kyiv')->format('H:i'))->toBe('10:00');
});

it('converts a modal or in-form action submit the same way, repeater rows included', function (): void {
    $this->postJson('/admin/datetime-input/actions/save', [
        'payload' => ['form' => [
            'starts_at' => '2026-07-01T07:30:00.000Z',
            'slots' => [['at' => '2026-12-01T08:00:00.000Z'], ['at' => null]],
        ]],
    ])->assertOk();

    // Summer time: UTC+3.
    expect(DatetimeInputPage::$actionForm)->toBe([
        'starts_at' => '2026-07-01 10:30:00',
        'slots' => [['at' => '2026-12-01 10:00:00'], ['at' => null]],
    ]);
});

it('leaves a naive app-local value, an empty one and garbage alone', function (): void {
    $children = [new Datetime('a'), new Datetime('b'), new Datetime('c'), new Datetime('d'), new Datetime('e'), new Datetime('f')];

    expect(DatetimeInput::normalize([
        'a' => '2026-12-01 10:00:00',
        'b' => null,
        'c' => 'tomorrow',
        'd' => '2026-12-01T10:00:00+02:00',
        'e' => "2026-12-01T08:00:00Z\n",
        'f' => ' 2026-12-01T08:00:00Z',
        'other' => '2026-12-01T08:00:00.000Z',
    ], $children))->toBe([
        'a' => '2026-12-01 10:00:00',
        'b' => null,
        'c' => 'tomorrow',
        'd' => '2026-12-01 10:00:00',
        'e' => "2026-12-01T08:00:00Z\n",
        'f' => ' 2026-12-01T08:00:00Z',
        'other' => '2026-12-01T08:00:00.000Z',
    ]);
});
