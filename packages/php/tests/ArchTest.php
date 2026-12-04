<?php

use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;

arch('it will not use debugging functions')
    ->expect(['dd', 'dump', 'ray'])
    ->each->not->toBeUsed();

// The client renders; a server-side component framework would be a second renderer.
// Checked at the dependency, not with arch()->toUse(): Pest cannot see uses of a
// class that is not installed, so the source check would pass vacuously.
it('the package does not require Livewire', function () {
    $composer = json_decode((string) file_get_contents(dirname(__DIR__).'/composer.json'), true);
    $packages = array_keys([...$composer['require'] ?? [], ...$composer['require-dev'] ?? []]);

    expect(preg_grep('#^livewire/#', $packages))->toBe([]);
});

// A docblock tag is invisible to a consumer at runtime; the notice is what reaches
// their deprecation log. Laravel swallows it in tests — see LinkCanonTest for how
// to assert it.
it('every @deprecated public method triggers E_USER_DEPRECATED', function () {
    // Known debt, not a precedent: perPage() predates the rule.
    $knownDebt = ['Tbtop\Admin\Dsl\TableBuilder::perPage'];

    $missing = [];
    foreach (srcClasses() as $class) {
        foreach ((new ReflectionClass($class))->getMethods(ReflectionMethod::IS_PUBLIC) as $method) {
            $id = $method->class.'::'.$method->name;
            if ($method->class !== $class || ! str_contains((string) $method->getDocComment(), '@deprecated')) {
                continue;
            }
            $lines = file((string) $method->getFileName());
            $body = implode('', array_slice($lines, $method->getStartLine() - 1, $method->getEndLine() - $method->getStartLine() + 1));
            if (! str_contains($body, 'E_USER_DEPRECATED') && ! in_array($id, $knownDebt, true)) {
                $missing[] = $id;
            }
        }
    }

    expect($missing)->toBe([], 'Add trigger_error("...", E_USER_DEPRECATED) to these methods (pattern: Navigation/NavItem.php).');
});

// ---------------------------------------------------------------------------
// One pass for collecting children
// ---------------------------------------------------------------------------
// Deciding which children reach the wire lives in ChildInclusion alone. A
// second implementation is how the pass splintered before: every collection
// point (layout children, form children, table columns/filters/actions, modal
// bodies) had to remember the rule, and several forgot.

it('keeps the authorization predicate in one source file', function () {
    $offenders = [];
    foreach (sourceFiles() as $path) {
        $source = (string) file_get_contents($path);
        if (str_contains($source, 'isAuthorized()') && basename($path) !== 'ChildInclusion.php') {
            $offenders[] = substr($path, strpos($path, '/src/') + 1);
        }
    }

    // ActionBuilder declares isAuthorized(); S::reachableAction() re-checks it
    // authoritatively per request, which is the deliberate second gate. The
    // controllers reach it only through that lookup.
    expect($offenders)->toBe([
        'src/Dsl/ActionBuilder.php',
        'src/Dsl/S.php',
    ]);
});

// The guard that makes the test above non-vacuous: the pass has to run where
// every node is built, not only in the S factories that remember to call it.
// `new Node($kind, [...])` is how a consumer authors a custom block.
it('filters children inside the Node constructor', function () {
    $constructor = (string) file_get_contents(dirname(__DIR__).'/src/Dsl/Node.php');

    expect($constructor)->toContain('ChildInclusion::filter');
});

/** @return list<string> Absolute paths of every PHP file under src/. */
function sourceFiles(): array
{
    $root = dirname(__DIR__).'/src';
    $files = [];
    /** @var iterable<SplFileInfo> $it */
    $it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($root));
    foreach ($it as $file) {
        if ($file->getExtension() === 'php') {
            $files[] = $file->getPathname();
        }
    }
    sort($files);

    return $files;
}

/** @return list<class-string> Every class, trait and enum declared under src/ (PSR-4). */
function srcClasses(): array
{
    $root = dirname(__DIR__).'/src/';
    $classes = [];
    foreach (sourceFiles() as $path) {
        $class = 'Tbtop\\Admin\\'.str_replace(['/', '.php'], ['\\', ''], substr($path, strlen($root)));
        if (class_exists($class) || trait_exists($class) || enum_exists($class)) {
            $classes[] = $class;
        }
    }

    return $classes;
}
