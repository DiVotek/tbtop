<?php

use Tbtop\Admin\Dsl\S;

it('RuleWalker: multiple select yields array on field key and in: on element key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('tags')->multiple()->rules('in:php,js,go'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'nullable'],
        'tags.*' => ['in:php,js,go'],
    ]);
});

it('RuleWalker: required multiple select puts required on field key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('categories')->multiple()->required()->rules('in:a,b'),
    ]);

    expect($form->collectRules())->toBe([
        'categories' => ['array', 'required'],
        'categories.*' => ['in:a,b'],
    ]);
});

it('RuleWalker: multiple select with no extra rules yields array and nullable', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('flags')->multiple(),
    ]);

    expect($form->collectRules())->toBe([
        'flags' => ['array', 'nullable'],
    ]);
});

it('RuleWalker: non-multiple select is unaffected by multiple select logic', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('role')->rules('in:admin,editor'),
    ]);

    expect($form->collectRules())->toBe([
        'role' => ['in:admin,editor'],
    ]);
});

it('RuleWalker: size on multiple select lands on field key, not element key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('tags')->multiple()->rules('size:3'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'size:3', 'nullable'],
    ]);
});

it('RuleWalker: distinct on multiple select lands on element key, where Laravel checks duplicates', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('tags')->multiple()->rules('distinct'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'nullable'],
        'tags.*' => ['distinct'],
    ]);
});

it('RuleWalker: conditional required on multiple select lands on field key, not element key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('tags')->multiple()->rules('required_unless:active,false|in:a,b'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'required_unless:active,false', 'nullable'],
        'tags.*' => ['in:a,b'],
    ]);
});

it('RuleWalker: implicit rules (filled, missing*, prohibited*) on multiple select land on field key', function () {
    $s = new S;
    $form = $s->form('post', [
        $s->select('tags')->multiple()->rules('filled|missing_if:kind,draft|prohibited_unless:active,true|in:a,b'),
    ]);

    expect($form->collectRules())->toBe([
        'tags' => ['array', 'filled', 'missing_if:kind,draft', 'prohibited_unless:active,true'],
        'tags.*' => ['in:a,b'],
    ]);
});
