<?php

namespace Tbtop\Admin\Dsl\Fields;

use Closure;

/**
 * Media-library picker field.
 *
 * Wires as kind=media. Value: single id (string|int) or array of ids when
 * ->multiple(). Persistence is the developer's responsibility (like all fields).
 */
final class MediaPicker extends Field
{
    protected const RESOLVABLE = [...parent::RESOLVABLE, 'variant'];

    protected function kind(): string
    {
        return 'media';
    }

    /** Allow selecting more than one item. */
    public function multiple(bool $value = true): static
    {
        return $this->set('multiple', $value);
    }

    /** Allow drag-to-reorder when multiple is enabled. */
    public function reorderable(bool $value = true): static
    {
        return $this->set('reorderable', $value);
    }

    /**
     * Filter which MIME types are visible/uploadable in the picker.
     *
     * @param  list<string>  $mimes  e.g. ['image/*', 'application/pdf']
     */
    public function accept(array $mimes): static
    {
        return $this->set('accept', $mimes);
    }

    /**
     * Visual variant of the picker. Applies to single-select only —
     * ->multiple() always renders a list of file rows regardless of variant.
     *
     * @param  'inline'|'preview'|(Closure(): ('inline'|'preview'))  $variant  'inline' (default) — a file row with
     *                                                                         thumbnail, name and Replace; 'preview' — a
     *                                                                         clickable large-preview block.
     */
    public function variant(string|Closure $variant): static
    {
        return $this->set('variant', self::typedDeferral($variant, 'string', 'MediaPicker::variant'));
    }

    /**
     * Multiple only: put the selected files under a header showing their
     * count, first thumbnails and total size; the header folds the list.
     */
    public function collapsible(bool $value = true): static
    {
        return $this->set('collapsible', $value);
    }

    /**
     * Multiple only: start with the list folded. Implies ->collapsible().
     */
    public function collapsed(bool $value = true): static
    {
        return $this->set('collapsed', $value);
    }
}
