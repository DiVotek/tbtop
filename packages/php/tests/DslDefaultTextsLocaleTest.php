<?php

use Tbtop\Admin\Dsl\Actions\FormActions;
use Tbtop\Admin\Dsl\Actions\ViewAction;
use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\S;

/**
 * The labels the DSL writes itself (view modal, form footer, Yes/No options,
 * the copy toast) read from the panel's catalog: English by default,
 * Ukrainian when the app locale is uk.
 */
function dslDefaultTexts(): array
{
    $s = new S;
    $wire = static fn (mixed $node): array => json_decode(json_encode($node), true);
    $view = $wire(ViewAction::make($s, static fn (): array => [], static fn () => $s->stack([])));
    $footer = $wire(FormActions::saveCancel($s, '/admin/posts'));
    $actions = $s->collectedActions();

    return [
        'view' => $view['options']['label'],
        'viewTitle' => $view['options']['spec']['title'],
        'close' => $wire($actions['viewClose'])['options']['label'],
        'save' => $footer['options']['children'][0]['options']['label'],
        'cancel' => $footer['options']['children'][1]['options']['label'],
        'ternary' => array_column($wire($s->radio('published')->ternary())['options']['options'], 'label'),
        'copied' => $wire(Column::make('code')->copyable())['copyable']['message'],
    ];
}

it('writes the DSL default texts in English by default', function (): void {
    expect(dslDefaultTexts())->toBe([
        'view' => 'View',
        'viewTitle' => 'View record',
        'close' => 'Close',
        'save' => 'Save',
        'cancel' => 'Cancel',
        'ternary' => ['Any', 'Yes', 'No'],
        'copied' => 'Copied',
    ]);
});

it('writes the DSL default texts in the app locale', function (): void {
    app()->setLocale('uk');

    expect(dslDefaultTexts())->toBe([
        'view' => 'Переглянути',
        'viewTitle' => 'Перегляд запису',
        'close' => 'Закрити',
        'save' => 'Зберегти',
        'cancel' => 'Скасувати',
        'ternary' => ['Будь-яке', 'Так', 'Ні'],
        'copied' => 'Скопійовано',
    ]);
});
