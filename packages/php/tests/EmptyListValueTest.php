<?php

use Illuminate\Support\Facades\Validator;
use Tbtop\Admin\Dsl\RuleWalker;
use Tbtop\Admin\Dsl\S;

/**
 * The client submits null for a list it emptied (last file removed, dependent
 * reset) and for a record whose JSON column is NULL; that must save unless a
 * rule demands a value.
 */
function emptyListErrors(array $fields, array $data): array
{
    $form = (new S)->form('post', $fields);
    $rules = RuleWalker::bindUploadPaths($form->collectRules(), $form->getFields(), []);

    return Validator::make($data, $rules)->errors()->toArray();
}

it('accepts null for a list field without static options', function () {
    $s = new S;
    $errors = emptyListErrors([
        $s->select('tags')->multiple()->query(fn () => []),
        $s->select('flags')->multiple(),
        $s->upload('gallery')->multiple(),
        $s->togglebuttons('modes')->multiple(),
    ], ['tags' => null, 'flags' => null, 'gallery' => null, 'modes' => null]);

    expect($errors)->toBe([]);
});

it('still rejects null for a required list field', function () {
    $s = new S;
    $errors = emptyListErrors([
        $s->select('tags')->multiple()->query(fn () => [])->required(),
        $s->upload('gallery')->multiple()->required(),
    ], ['tags' => null, 'gallery' => null]);

    expect(array_keys($errors))->toBe(['tags', 'gallery']);
});

it('accepts null for a translatable multiple upload', function () {
    $s = new S;
    $errors = emptyListErrors([
        $s->upload('gallery')->multiple()->translatable(),
    ], ['gallery' => ['en' => null]]);

    expect($errors)->toBe([]);
});
