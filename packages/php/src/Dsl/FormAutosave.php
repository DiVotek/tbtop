<?php

namespace Tbtop\Admin\Dsl;

use InvalidArgumentException;

/**
 * A form's autosave: the page action it runs and its timing, as the wire's
 * form `autosave` option. See FormBuilder::autosave().
 */
final class FormAutosave
{
    public function __construct(
        public readonly string $action,
        public readonly int $idle = 10,
        public readonly int $max = 60,
    ) {
        if ($action === '') {
            throw new InvalidArgumentException('Form autosave needs an action name.');
        }
        if ($idle < 1) {
            throw new InvalidArgumentException('Form autosave idle must be at least 1 second.');
        }
        if ($max < $idle) {
            throw new InvalidArgumentException('Form autosave max must be at least its idle seconds.');
        }
    }

    /** @return array{action: string, idle: int, max: int} */
    public function toArray(): array
    {
        return ['action' => $this->action, 'idle' => $this->idle, 'max' => $this->max];
    }
}
