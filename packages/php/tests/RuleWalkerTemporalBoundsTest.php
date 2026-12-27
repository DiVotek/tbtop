<?php

use Illuminate\Support\Facades\Validator;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Tests\TestCase;
use Tbtop\Admin\Validation\DaterangeOrder;

uses(TestCase::class);

/*
 * Regression: a date's minDate()/maxDate() and a daterange's from <= to were
 * enforced by the picker alone; a crafted request saved any value.
 */

function temporalErrors(array $fields, array $data): array
{
    $form = (new S)->form('f', $fields);

    return Validator::make($data, $form->collectRules())->errors()->toArray();
}

it('a date with minDate/maxDate gets after_or_equal/before_or_equal and stays nullable', function (): void {
    $form = (new S)->form('f', [(new S)->date('day')->minDate('2026-01-01')->maxDate('2026-12-31')]);

    expect($form->collectRules())->toBe([
        'day' => ['nullable', 'after_or_equal:2026-01-01', 'before_or_equal:2026-12-31'],
    ]);
});

it('a date outside its bounds fails, inside or empty passes', function (): void {
    $s = new S;
    $field = fn () => [$s->date('day')->minDate('2026-01-01')->maxDate('2026-12-31')];

    expect(temporalErrors($field(), ['day' => '2025-12-31']))->toHaveKey('day')
        ->and(temporalErrors($field(), ['day' => '2027-01-01']))->toHaveKey('day')
        ->and(temporalErrors($field(), ['day' => '2026-06-01']))->toBe([])
        ->and(temporalErrors($field(), ['day' => null]))->toBe([]);
});

it('a required bounded date keeps required instead of nullable', function (): void {
    $form = (new S)->form('f', [(new S)->date('day')->required()->minDate('2026-01-01')]);

    expect($form->collectRules())->toBe(['day' => ['required', 'after_or_equal:2026-01-01']]);
});

it('a date without bounds is unchanged', function (): void {
    $form = (new S)->form('f', [(new S)->date('day')]);

    expect($form->collectRules())->toBe(['day' => ['nullable']]);
});

it('a daterange whose end comes before its start fails', function (): void {
    $s = new S;
    $rules = (new S)->form('f', [$s->daterange('period')])->collectRules();

    expect($rules['period'][1] ?? null)->toBeInstanceOf(DaterangeOrder::class)
        ->and(temporalErrors([$s->daterange('period')], ['period' => ['from' => '2026-12-05', 'to' => '2026-12-01']])['period'][0] ?? '')
        ->toBe('The period field must be a date after or equal to 2026-12-05.')
        ->and(temporalErrors([$s->daterange('period')], ['period' => ['from' => '2026-12-01', 'to' => '2026-12-05']]))->toBe([])
        ->and(temporalErrors([$s->daterange('period')], ['period' => ['from' => '2026-12-01', 'to' => null]]))->toBe([])
        ->and(temporalErrors([$s->daterange('period')], ['period' => null]))->toBe([]);
});
