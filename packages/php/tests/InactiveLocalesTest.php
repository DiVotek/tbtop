<?php

use Illuminate\Support\Facades\Validator;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Validation\InactiveLocales;

// Mirrors Go's TestAnInactiveLocaleIsAcceptedAndKept: turning a language off
// and on again keeps its translations; a key that is no locale code is dropped.
it('keeps inactive locales in top-level and repeater translatable fields', function () {
    config(['tbtop-admin.content_locales' => ['uk'], 'tbtop-admin.default_content_locale' => 'uk']);
    $s = new S;
    $form = $s->form('post', [
        $s->text('title')->translatable()->required(),
        $s->repeater('rows')->fields([$s->text('h')->translatable()]),
        $s->keyvalue('meta'),
    ]);
    $input = [
        'title' => ['en' => 'Home', 'uk' => 'Головна', '<b>' => 'junk', 'fr' => ['x' => 'an object']],
        'rows' => [['h' => ['en' => 'Hi', 'uk' => 'Привіт']]],
        'meta' => ['a' => '1'],
    ];
    $validator = Validator::make($input, $form->collectRules());

    $validated = InactiveLocales::keep($validator->getRules(), $input, $validator->validate());

    expect($validated['title'])->toBe(['uk' => 'Головна', 'en' => 'Home'])
        ->and($validated['rows'][0]['h'])->toEqual(['uk' => 'Привіт', 'en' => 'Hi'])
        ->and($validated['meta'])->toBe(['a' => '1']);
});
