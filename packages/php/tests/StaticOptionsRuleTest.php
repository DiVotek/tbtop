<?php

use Illuminate\Support\Facades\Validator;
use Tbtop\Admin\Dsl\S;

function staticOptionsList(): array
{
    return [
        ['value' => 'draft', 'label' => 'Draft'],
        ['value' => 'published', 'label' => 'Published', 'disabled' => true],
    ];
}

it('static options: select, radio and single toggle buttons get in on their key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('status')->options(staticOptionsList()),
        $s->radio('kind')->options(staticOptionsList())->required(),
        $s->togglebuttons('mode')->options(staticOptionsList())->rules('string'),
    ]);

    expect($form->collectRules())->toBe([
        'status' => ['nullable', 'in:"draft","published"'],
        'kind' => ['required', 'in:"draft","published"'],
        'mode' => ['string', 'nullable', 'in:"draft","published"'],
    ]);
});

it('static options: list fields check each element under key.*', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->checkboxlist('tags')->options(staticOptionsList()),
        $s->select('labels')->multiple()->options(staticOptionsList())->rules('required'),
        $s->togglebuttons('modes')->multiple()->options(staticOptionsList())->rules('max:2'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'nullable'],
        'tags.*' => ['in:"draft","published"'],
        'labels' => ['array', 'required'],
        'labels.*' => ['in:"draft","published"'],
        'modes' => ['array', 'max:2', 'nullable'],
        'modes.*' => ['in:"draft","published"'],
    ]);
});

it('static options: open option sources, allowAnyValue() and an own in rule get none', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('author')->query(fn () => []),
        $s->select('tag')->options(staticOptionsList())->creatable([$s->text('name')], fn () => ['value' => 'x', 'label' => 'x']),
        $s->select('role')->options(staticOptionsList())->rules('in:draft'),
        $s->select('empty'),
        $s->checkboxlist('bare'),
        $s->checkboxlist('plain')->rules('max:3'),
        $s->radio('legacy')->options(staticOptionsList())->allowAnyValue(),
    ]);

    expect($form->collectRules())->toBe([
        'author' => ['nullable'],
        'tag' => ['nullable'],
        'role' => ['in:draft'],
        'empty' => ['nullable'],
        'bare' => ['nullable'],
        'plain' => ['max:3'],
        'legacy' => ['nullable'],
    ]);
});

it('static options: a value outside the options is refused, an empty one is not', function () {
    $s = new S;
    $rules = $s->form('post', [
        $s->select('status')->options(staticOptionsList())->requiredIf('other', '=', 'x'),
        $s->checkboxlist('tags')->options(staticOptionsList()),
    ])->collectRules();
    $passes = fn (array $data): bool => Validator::make($data, $rules)->passes();

    expect($passes(['status' => 'hacked', 'tags' => ['draft']]))->toBeFalse()
        ->and($passes(['status' => 'draft', 'tags' => ['draft', 'nope']]))->toBeFalse()
        ->and($passes(['status' => 'draft', 'tags' => 'draft']))->toBeFalse()
        ->and($passes(['status' => null, 'tags' => null]))->toBeTrue()
        ->and($passes(['status' => '', 'tags' => []]))->toBeTrue()
        ->and($passes(['other' => 'x', 'status' => null, 'tags' => null]))->toBeFalse()
        ->and($passes(['status' => 'published', 'tags' => ['published']]))->toBeTrue();
});

it('static options: a quote or comma in a value survives the rule string', function () {
    $s = new S;
    $rules = $s->form('post', [
        $s->select('q')->options([['value' => 'a,"b"', 'label' => 'x']]),
    ])->collectRules();

    expect(Validator::make(['q' => 'a,"b"'], $rules)->passes())->toBeTrue()
        ->and(Validator::make(['q' => 'a'], $rules)->passes())->toBeFalse();
});

it('static options: an enum option list implies the rule too', function () {
    $s = new S;
    $rules = $s->form('post', [
        $s->radio('status')->options(StaticOptionsStatus::class),
    ])->collectRules();

    expect($rules)->toBe(['status' => ['nullable', 'in:"open","closed"']]);
});

enum StaticOptionsStatus: string
{
    case Open = 'open';
    case Closed = 'closed';
}
