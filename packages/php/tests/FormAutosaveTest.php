<?php

use Tbtop\Admin\Dsl\FormBuilder;

function autosaveOptions(FormBuilder $form): ?array
{
    return json_decode(json_encode($form), true)['options']['autosave'] ?? null;
}

it('serializes autosave with its default timing', function () {
    $form = (new FormBuilder('page'))->autosave('saveDraft');

    expect(autosaveOptions($form))->toBe(['action' => 'saveDraft', 'idle' => 10, 'max' => 60]);
});

it('serializes custom autosave timing', function () {
    $form = (new FormBuilder('page'))->autosave('saveDraft', idle: 5, max: 30);

    expect(autosaveOptions($form))->toBe(['action' => 'saveDraft', 'idle' => 5, 'max' => 30]);
});

it('leaves autosave off by default and for a null action', function () {
    expect(autosaveOptions(new FormBuilder('page')))->toBeNull()
        ->and(autosaveOptions((new FormBuilder('page'))->autosave('saveDraft')->autosave(null)))->toBeNull()
        ->and(autosaveOptions((new FormBuilder('page'))->autosave('')))->toBeNull();
});

it('rejects autosave timing that cannot work', function (int $idle, int $max) {
    (new FormBuilder('page'))->autosave('saveDraft', idle: $idle, max: $max);
})->with([
    'zero idle' => [0, 60],
    'max below idle' => [30, 10],
])->throws(InvalidArgumentException::class);
