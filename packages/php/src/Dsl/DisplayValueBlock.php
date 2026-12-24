<?php

namespace Tbtop\Admin\Dsl;

use JsonSerializable;
use Tbtop\Admin\Dsl\Concerns\HasCopyable;
use Tbtop\Admin\Dsl\Concerns\HasWhen;
use Tbtop\Admin\Http\KindFormat;
use UnitEnum;

/**
 * Read-only display of a single value, formatted like a table column. Date/
 * money/number bake the formatted string into options.value; badge/boolean/
 * icon emit raw value + meta for the client (mirrors the table's column kinds).
 *
 * @method static self make(mixed $value)
 */
final class DisplayValueBlock implements JsonSerializable
{
    use HasCopyable;
    use HasWhen;

    private ?string $kind = null;

    /** @var array<string, mixed> */
    private array $kindMeta = [];

    private ?string $fieldName = null;

    private bool $multiline = false;

    private const BAKED_KINDS = ['date', 'datetime', 'number', 'money'];

    private function __construct(private readonly mixed $value) {}

    public static function make(mixed $value): self
    {
        return new self($value);
    }

    // -------------------------------------------------------------------------
    // Kind sugar (bodies mirror Column.php)
    // -------------------------------------------------------------------------

    /** Formats server-side and bakes the string into the wire — no format meta ships. */
    public function date(?string $format = null): self
    {
        $this->guardNotFieldBound('date');
        $clone = clone $this;
        $clone->kind = 'date';
        if ($format !== null) {
            $clone->kindMeta['format'] = $format;
        }

        return $clone;
    }

    /** Formats server-side and bakes the string into the wire — no format meta ships. */
    public function datetime(?string $format = null): self
    {
        $this->guardNotFieldBound('datetime');
        $clone = clone $this;
        $clone->kind = 'datetime';
        if ($format !== null) {
            $clone->kindMeta['format'] = $format;
        }

        return $clone;
    }

    /** Formats server-side and bakes the string into the wire — no format meta ships. */
    public function number(?int $decimals = null): self
    {
        $this->guardNotFieldBound('number');
        $clone = clone $this;
        $clone->kind = 'number';
        if ($decimals !== null) {
            $clone->kindMeta['decimals'] = $decimals;
        }

        return $clone;
    }

    /**
     * Formats server-side and bakes the string into the wire.
     * Takes minor units — the value is divided by 100, same as Column::money().
     */
    public function money(string $currency): self
    {
        $this->guardNotFieldBound('money');
        $clone = clone $this;
        $clone->kind = 'money';
        $clone->kindMeta['currency'] = $currency;

        return $clone;
    }

    /**
     * Bind this block to a modal-data field by name (client resolves the raw
     * value from useModalData() at render time, like a form field's `name`).
     * Incompatible with baked kinds (date/datetime/number/money) since their
     * formatting runs once at author time, before any live value exists.
     */
    public function field(string $name): self
    {
        if (in_array($this->kind, self::BAKED_KINDS, true)) {
            throw new \LogicException(
                "field() cannot combine with a baked kind (\"{$this->kind}\"): badge/boolean/icon or no kind only."
            );
        }
        $clone = clone $this;
        $clone->fieldName = $name;

        return $clone;
    }

    private function guardNotFieldBound(string $kind): void
    {
        if ($this->fieldName !== null) {
            throw new \LogicException("\"{$kind}\" cannot combine with field() — its formatting bakes at author time.");
        }
    }

    /**
     * Renders the value with `whitespace-pre-line` client-side, so embedded
     * newlines (e.g. a payload string baked as "key: value\nkey: value")
     * render as line breaks instead of collapsing into one line. Independent
     * of kind/field() — a plain-text concern, not a formatting one.
     */
    public function multiline(bool $enabled = true): self
    {
        $clone = clone $this;
        $clone->multiline = $enabled;

        return $clone;
    }

    /** Kind sugar: renders the value as a boolean icon (mirrors Column::boolean()); the raw value ships, the client renders the icon. */
    public function boolean(
        ?string $trueIcon = null,
        ?string $falseIcon = null,
        Color|string|null $trueColor = null,
        Color|string|null $falseColor = null,
    ): self {
        $clone = clone $this;
        $clone->kind = 'boolean';
        $meta = KindMetaBuilder::booleanMeta($trueIcon, $falseIcon, $trueColor, $falseColor);
        if ($meta !== []) {
            $clone->kindMeta['boolean'] = $meta;
        }

        return $clone;
    }

    /**
     * Ships the raw value plus its color and label maps and lets the client
     * render the badge — unlike date/money, nothing is baked server-side. $map
     * is an inline map ['new' => ['label' => 'New', 'color' => Color::Info]]
     * (both keys optional) or an enum class (HasLabel/HasColor, keyed by
     * ->value, ->name for a pure enum). An unmatched value renders as stored,
     * in gray. The color-only map ['paid' => Color::Success] was removed in
     * 0.10 and throws.
     *
     * @param  array<array-key, array{label?: string|null, color?: Color|string|null}|Color|string>|class-string<UnitEnum>  $map  value → descriptor (a bare color throws since 0.10), or an enum class
     */
    public function badge(array|string $map): self
    {
        $clone = clone $this;
        $clone->kind = 'badge';
        $clone->kindMeta['badge'] = KindMetaBuilder::badgeMeta($map);

        return $clone;
    }

    /**
     * Ships the raw value plus its icon map and lets the client render the
     * icon. An unmatched value falls back to plain text.
     *
     * @param  array<string, array{icon: string, color?: string}|string>  $map  value → ['icon', 'color'] or icon string
     */
    public function icon(array $map): self
    {
        $clone = clone $this;
        $clone->kind = 'icon';
        $clone->kindMeta['iconMap'] = $map;

        return $clone;
    }

    // -------------------------------------------------------------------------
    // Serialization
    // -------------------------------------------------------------------------

    /**
     * Client-render meta keys. Format keys (currency/format/decimals) are NOT
     * emitted: the value is already baked formatted, so they'd be dead weight.
     */
    private const CLIENT_META_KEYS = ['badge', 'boolean', 'iconMap'];

    /** @return array<string, mixed> */
    public function jsonSerialize(): array
    {
        $options = ['value' => $this->displayValue()];
        if ($this->kind !== null) {
            $options['kind'] = $this->kind;
        }
        foreach (self::CLIENT_META_KEYS as $key) {
            if (isset($this->kindMeta[$key])) {
                $options[$key] = $this->kindMeta[$key];
            }
        }
        foreach ($this->copyableOption() as $key => $value) {
            $options[$key] = $value;
        }
        if ($this->fieldName !== null) {
            $options['field'] = $this->fieldName;
        }
        if ($this->multiline) {
            $options['multiline'] = true;
        }

        return (new Node('displayValue', $options))->jsonSerialize();
    }

    /**
     * Bake the formatted string for date/datetime/number/money; leave the raw
     * value for badge/boolean/icon (the client renders those). An enum case
     * becomes its stored value first (->value, ->name for a pure enum).
     */
    private function displayValue(): mixed
    {
        $value = $this->value instanceof UnitEnum ? EnumOptions::scalar($this->value) : $this->value;

        return KindFormat::apply($this->kind ?? '', $this->kindMeta, $value);
    }
}
