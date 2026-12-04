<?php

use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\S;

/**
 * Scenario 1 — Parity: KindClass::make('x') produces the same node as $s->kind('x').
 * Loops over every entry in the kind→class map on S.
 *
 * Scope note: this asserts PHP factory ↔ PHP magic dispatch, NOT PHP ↔ client.
 * The client mapping is documented in docs/ai/fields.md and gated via
 * KitchenSinkPage + ContractTest (kinds are an open string, no closed enum).
 */
it('FieldKindParity: every built-in kind class make() matches s->kind() output', function (string $kind) {
    $s = new S;

    $viaS = json_encode($s->$kind('x'));
    $viaClass = json_encode(S::makeField($kind, 'x'));

    expect($viaClass)->toBe($viaS, "S::makeField('{$kind}') and \$s->{$kind}() build different nodes: add the kind=>class entry to S::kindMap() so both paths build the same Field class.");
})->with(S::BUILT_IN_KINDS);

/**
 * Scenario 2 — Completeness: every kind in the public BUILT_IN_KINDS list is
 * present in the bootstrapped kind→class map (and resolves to a Field class).
 * Guards against a built-in drifting out of the registered map (or vice-versa).
 *
 * Asserts a SUBSET, not set-equality: the live kindMap may also carry
 * consumer kinds added via S::register() (e.g. the demo's `rating`, or
 * FieldRegistryTest), which are intentionally NOT in BUILT_IN_KINDS. Requiring
 * exact equality would make this test order-dependent on whichever suite
 * registered a custom kind first.
 */
it('FieldKindParity: every BUILT_IN_KINDS entry is registered in the kindMap', function () {
    $registered = S::builtInKindClasses();

    foreach (S::BUILT_IN_KINDS as $kind) {
        expect($registered)->toHaveKey($kind, message: "Built-in kind '{$kind}' is listed in S::BUILT_IN_KINDS but missing from S::kindMap().");
        expect(is_subclass_of($registered[$kind], Field::class))->toBeTrue();
    }
});

/**
 * Scenario 3 — Discoverability: every built-in kind reachable through __call
 * carries an @method line on S. Without one the call works at runtime but
 * PHPStan reports an undefined method, and a consumer reads that as "the field
 * does not exist" (this is what happened to `daterange`).
 *
 * `in` is excluded on purpose: it is filter-bar only and is reached through the
 * typed inFilter(), so it is already visible to static analysis. If it ever
 * becomes a form field, drop it from this list rather than annotating around it.
 */
it('FieldKindParity: every BUILT_IN_KINDS entry has an @method annotation on S', function () {
    $filterBarOnly = ['in'];

    $doc = (new ReflectionClass(S::class))->getDocComment();
    expect($doc)->toBeString();

    preg_match_all('/@method\s+\S+\s+(\w+)\(/', (string) $doc, $matches);
    $annotated = $matches[1];

    $expected = array_diff(S::BUILT_IN_KINDS, $filterBarOnly);

    expect(array_values(array_diff($expected, $annotated)))->toBe([], 'Add an @method line on S for each kind listed.');
});
