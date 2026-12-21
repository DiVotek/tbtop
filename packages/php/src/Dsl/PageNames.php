<?php

namespace Tbtop\Admin\Dsl;

use LogicException;

/**
 * Every named registration of one page (forms, actions, tables, charts,
 * stats), in order. Endpoints resolve them by name alone (the client posts
 * /actions/{name}, /tables/{name}), so two included registrations of one kind
 * under one name would let one run the other's handler: two tables with
 * DeleteAction would both delete through the last one, with the other table's
 * row ids. assertUnique() turns that into an error while the page is built.
 *
 * A when(false) registration neither clashes nor shadows: of same-named
 * entries the included one is resolved, whatever the order. Actions no
 * endpoint answers (no handle(), no query(): url(), submit(), a custom()
 * client handler) may repeat, so one SaveCancel footer can sit in two forms
 * and a header and a bulk ExportAction can both be "export".
 */
final class PageNames
{
    /** @var array<string, array<string, list<object>>> kind → name → registrations */
    private array $named = [];

    /**
     * @template T of object
     *
     * @param  T  $builder
     * @return T
     */
    public function register(string $kind, string $name, object $builder): object
    {
        $this->named[$kind][$name][] = $builder;

        return $builder;
    }

    /**
     * One entry per name: the first included registration, else the last one.
     *
     * @return array<string, object>
     */
    public function resolved(string $kind): array
    {
        return array_map(self::pick(...), $this->named[$kind] ?? []);
    }

    /** The included registration under $name, or null. */
    public function reachable(string $kind, string $name): ?object
    {
        foreach ($this->named[$kind][$name] ?? [] as $builder) {
            if (ChildInclusion::isConditionMet($builder)) {
                return $builder;
            }
        }

        return null;
    }

    /** @throws LogicException when two included registrations of one kind share a name */
    public function assertUnique(): void
    {
        foreach ($this->named as $kind => $byName) {
            foreach ($byName as $name => $builders) {
                if (self::clashes($builders)) {
                    throw new LogicException(
                        "Duplicate {$kind} name \"{$name}\" on one page: endpoints resolve {$kind}s by name, "
                        .'so one would run the other\'s handler. Give each a distinct name.'
                    );
                }
            }
        }
    }

    /** @param  list<object>  $builders */
    private static function pick(array $builders): object
    {
        foreach ($builders as $builder) {
            if (ChildInclusion::isConditionMet($builder)) {
                return $builder;
            }
        }

        return $builders[array_key_last($builders)];
    }

    /** @param  list<object>  $builders */
    private static function clashes(array $builders): bool
    {
        $count = 0;
        foreach ($builders as $builder) {
            $serverBound = ! ($builder instanceof ActionBuilder && $builder->isClientOnly());
            if ($serverBound && ChildInclusion::isConditionMet($builder)) {
                $count++;
            }
        }

        return $count > 1;
    }
}
