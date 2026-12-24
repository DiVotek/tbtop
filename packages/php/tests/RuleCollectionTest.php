<?php

use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\S;

it('collects laravel rules from fields nested in layout', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->section(['title' => 'Main'], [
            $s->text('title')->required()->rules('max:200'),
            $s->number('rating')->rules('numeric'),
        ]),
    ]);

    expect($form->collectRules())->toBe([
        'title' => ['required', 'max:200'],
        'rating' => ['numeric'],
    ]);
});

it('prefixes repeater sub-field rules with parent.*.', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->repeater('sections')->rules('array|max:10')->set('fields', [
            $s->text('heading')->required(),
            $s->textarea('body'),
        ]),
    ]);

    expect($form->collectRules())->toBe([
        'sections' => ['array', 'max:10'],
        'sections.*.heading' => ['required'],
        'sections.*.body' => ['nullable'],
    ]);
});

it('prefixes nested repeater rules through both levels', function () {
    $s = new S;
    $form = $s->form('menu', [
        $s->repeater('items')->set('fields', [
            $s->text('label')->required(),
            $s->repeater('children')->set('fields', [
                $s->text('label')->required(),
            ]),
        ]),
    ]);

    expect($form->collectRules())->toBe([
        'items' => ['nullable'],
        'items.*.label' => ['required'],
        'items.*.children' => ['nullable'],
        'items.*.children.*.label' => ['required'],
    ]);
});

// A regex: pattern passed as a string would be split on its own '|'. The shared
// CollectsRules guard rejects it on both Field and Column; pass it as an array.

it('rejects a regex: rule passed as a string on a field', function () {
    $s = new S;

    expect(fn () => $s->slug('slug')->rules('regex:/^[a-z]+$/'))
        ->toThrow(InvalidArgumentException::class, 'pass regex rules as an array');
});

it('rejects a regex: rule passed as a string on an editable column', function () {
    expect(fn () => Column::make('slug')->textInput()->rules('regex:/^[a-z]+$/'))
        ->toThrow(InvalidArgumentException::class, 'pass regex rules as an array');
});

it('accepts a regex: rule passed as an array element on a column', function () {
    $col = Column::make('slug')->textInput()->rules(['regex:/^[a-z]+$/']);

    expect($col->editRuleEntries())->toBe(['regex:/^[a-z]+$/']);
});

// set() is a documented escape hatch, so sub-fields reach a Field under either
// child list key. Rules used to be collected from 'fields' only: input attached
// under 'children' rendered but was never validated.

it('collects sub-field rules attached under the children key', function () {
    $s = new S;
    $form = $s->form('menu', [
        $s->repeater('items')->set('children', [
            $s->text('label')->required(),
        ]),
    ]);

    expect($form->collectRules())->toBe([
        'items' => ['nullable'],
        'items.*.label' => ['required'],
    ]);
});

it('collects sub-field rules from both child list keys at once', function () {
    $s = new S;
    $form = $s->form('menu', [
        $s->repeater('items')
            ->fields([$s->text('from_fields')->required()])
            ->set('children', [$s->text('from_children')->required()]),
    ]);

    expect($form->collectRules())->toBe([
        'items' => ['nullable'],
        'items.*.from_children' => ['required'],
        'items.*.from_fields' => ['required'],
    ]);
});

// A field serialized with ->toNode() before reaching the form loses its rule
// list (a Node carries only constraints) and, for a repeater, the `name.*.`
// prefix of its sub-fields. That is an authoring mistake, so the walker
// refuses it instead of validating a payload that silently differs from the form.

it('throws when a repeater reaches the rule walk as a serialized Node', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->repeater('sections')->rules('array|max:10')->fields([
            $s->text('heading')->required(),
        ])->toNode(),
    ]);

    expect(fn () => $form->collectRules())
        ->toThrow(InvalidArgumentException::class, '"sections"')
        ->and(fn () => $form->collectAttributes())
        ->toThrow(InvalidArgumentException::class, 'Repeater');
});

it('throws when a leaf field reaches the rule walk as a serialized Node', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->section(['title' => 'Main'], [
            $s->text('title')->required()->toNode(),
        ]),
    ]);

    expect(fn () => $form->collectRules())
        ->toThrow(InvalidArgumentException::class, '"title"');
});

it('gives a number field the numeric rule it implies', function () {
    $s = new S;
    $form = $s->form('product', [
        $s->number('price'),
        $s->number('stock')->required()->rules('min:0'),
        $s->number('rating')->rules('numeric'),
        $s->repeater('rows')->set('fields', [$s->number('qty')]),
    ]);

    expect($form->collectRules())->toBe([
        'price' => ['numeric', 'nullable'],
        'stock' => ['required', 'min:0', 'numeric'],
        'rating' => ['numeric'],
        'rows' => ['nullable'],
        'rows.*.qty' => ['numeric', 'nullable'],
    ]);
});

it('refuses text a number field could not read, and accepts an empty one', function () {
    $s = new S;
    $rules = $s->form('product', [$s->number('price')])->collectRules();

    expect(validator(['price' => '1 2'], $rules)->fails())->toBeTrue()
        ->and(validator(['price' => null], $rules)->passes())->toBeTrue()
        ->and(validator(['price' => 12.5], $rules)->passes())->toBeTrue();
});
