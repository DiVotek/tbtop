<?php

namespace Tbtop\Admin\Dsl\Fields;

use Closure;
use InvalidArgumentException;

final class Richtext extends Field
{
    protected const RESOLVABLE = [...parent::RESOLVABLE, 'placeholder'];

    /** @var list<Embed> */
    private array $embeds = [];

    private ?int $maxEmbeds = null;

    protected function kind(): string
    {
        return 'richtext';
    }

    /**
     * Placeholder text shown in the empty editor.
     *
     * @param  string|(Closure(): string)  $text
     */
    public function placeholder(string|Closure $text): static
    {
        return $this->set('placeholder', self::typedDeferral($text, 'string', 'Richtext::placeholder'));
    }

    /**
     * Lets the editor insert pictures from the media library: the toolbar "Image" button
     * and /image open the media picker, a dropped or pasted image file is uploaded to the
     * library. The document stores {type: "image", version: 1, mediaId, src, alt}: mediaId
     * is what a site renders (the item's current URL), src only the editor preview.
     * Needs the panel's media library.
     */
    public function images(bool $value = true): static
    {
        return $this->set('images', $value);
    }

    /**
     * Block kinds the editor can insert as cards (slash menu "Blocks" group and
     * the toolbar "Block" button). Each embed's data is validated against its
     * fields on save, in every locale of a translatable field.
     *
     * @param  list<Embed>  $embeds
     */
    public function embeds(array $embeds): static
    {
        $kinds = [];
        foreach ($embeds as $embed) {
            if (isset($kinds[$embed->kind])) {
                throw new InvalidArgumentException("Richtext \"{$this->name}\": embed kind \"{$embed->kind}\" is declared twice.");
            }
            $kinds[$embed->kind] = true;
        }
        $this->embeds = $embeds;

        return $this->set('embeds', $this->embeds);
    }

    /** Server-side cap on embeds per document (at least 1); a save with more fails on the field. No limit by default. */
    public function maxEmbeds(int $max): static
    {
        if ($max < 1) {
            throw new InvalidArgumentException("Richtext \"{$this->name}\": maxEmbeds must be at least 1, got {$max}.");
        }
        $this->maxEmbeds = $max;

        return $this;
    }

    /** @return list<Embed> */
    public function getEmbeds(): array
    {
        return $this->embeds;
    }

    public function getMaxEmbeds(): ?int
    {
        return $this->maxEmbeds;
    }

    /**
     * Every included field of every embed. Kept out of childFields(): rule,
     * default and translatable walkers must not treat them as the form's own.
     *
     * @return list<mixed>
     */
    public function embedFields(): array
    {
        $out = [];
        foreach ($this->embeds as $embed) {
            $out = [...$out, ...$embed->includedFields()];
        }

        return $out;
    }

    public function findEmbed(string $kind): ?Embed
    {
        foreach ($this->embeds as $embed) {
            if ($embed->kind === $kind) {
                return $embed;
            }
        }

        return null;
    }
}
