<?php

namespace Tbtop\Admin\Dsl;

use Closure;
use JsonSerializable;
use Tbtop\Admin\Dsl\Concerns\HasWhen;
use Tbtop\Admin\Dsl\Fields\Daterange;
use Tbtop\Admin\Dsl\Fields\Embed;
use Tbtop\Admin\Dsl\Fields\Field;
use Tbtop\Admin\Dsl\Fields\Relation;
use Tbtop\Admin\Dsl\Fields\Richtext;
use Tbtop\Admin\Dsl\Fields\Select;
use Tbtop\Admin\Dsl\Fields\Upload;
use Tbtop\Admin\Panels\CurrentPanel;
use Tbtop\Admin\Uploads\RecordUploadUrls;

final class FormBuilder implements JsonSerializable
{
    use HasWhen;

    /** @var list<mixed> */
    private array $children = [];

    /** @var array<string, mixed> */
    private array $record = [];

    private ?Closure $onSubmit = null;

    private ?bool $guardUnsaved = null;

    private ?FormAutosave $autosave = null;

    /** @param  list<mixed>  $children Nodes and builders. */
    public function __construct(public readonly string $name, array $children = [])
    {
        $this->children = $children;
    }

    /**
     * Seeds initial form data (lands in page props). Explicit keys here win
     * over a field's own default() — RecordDefaults only fills in keys absent
     * from $record, so record(['x' => null]) keeps the explicit null instead
     * of the field default. A scalar value for a translatable field is
     * expanded into a per-locale map (see TranslatableRecord::normalize),
     * with the scalar assigned to the default content locale.
     *
     * @param  array<string, mixed>  $record  Initial form data, lands in page props.
     */
    public function record(array $record): self
    {
        $this->record = $record;

        return $this;
    }

    /**
     * Server-side handler run after validation passes, never serialized.
     * It receives an ActionCtx (validated input at $ctx->form, plus user,
     * request and route params) — not a bare array. Return an Effects
     * instance, or a string to redirect there.
     */
    public function onSubmit(Closure $handler): self
    {
        $this->onSubmit = $handler;

        return $this;
    }

    /** Per-form override for the unsaved-changes navigation guard. */
    public function guardUnsaved(bool $enabled): self
    {
        $this->guardUnsaved = $enabled;

        return $this;
    }

    /**
     * Saves the form in the background by running the page action `$action`
     * (a server action that needs the form, usually ->withoutValidation()):
     * `$idle` seconds after the last change, and at least every `$max` seconds
     * while the user keeps typing. Off by default; pass null to leave it off
     * for this render (e.g. once the record is published).
     *
     * The run is quiet: no reload, no toast, the page keeps focus and what is
     * typed meanwhile. Of the action's effects only setFormData on values no
     * field renders (a lock version in the record) is applied. A lost
     * connection is retried; a refusal (conflict, forbidden, validation,
     * haltModal) stops autosave with one message. Submit and form actions wait
     * for a running autosave.
     */
    public function autosave(?string $action, int $idle = 10, int $max = 60): self
    {
        $this->autosave = $action === null || $action === '' ? null : new FormAutosave($action, $idle, $max);

        return $this;
    }

    public function submitHandler(): ?Closure
    {
        return $this->onSubmit;
    }

    /**
     * Defaults seed before normalize, so a scalar default on a translatable
     * field is expanded into a locale map like any other value, and a date
     * field's ISO-instant value is cut to its day (see DateRecord).
     *
     * @return array<string, mixed>
     */
    public function recordData(): array
    {
        $children = $this->includedChildren();
        $seeded = RecordDefaults::apply($this->record, $children);
        $normalized = TranslatableRecord::normalize(DateRecord::normalize($seeded, $children), $children);

        return SecretRecord::strip($normalized, $children);
    }

    /**
     * The record with each stored upload as `{path, url}`: the form's own and
     * those in repeater rows (see RecordUploadUrls).
     *
     * @param  array<string, mixed>  $record
     * @param  array<string, string>  $pageParams
     * @return array<string, mixed>
     */
    public function applyUploadUrls(array $record, ?string $pageRouteName, array $pageParams = []): array
    {
        return RecordUploadUrls::apply($record, $this->includedChildren(), $pageRouteName, $pageParams);
    }

    /**
     * Submitted input as the form's onSubmit sees it: a secret() password's
     * `null` is dropped unless the field is clearable() (see SecretRecord).
     *
     * @param  array<string, mixed>  $input
     * @return array<string, mixed>
     */
    public function applySecretInput(array $input): array
    {
        return SecretRecord::applyInput($input, $this->includedChildren());
    }

    /** Laravel validation rules collected from descendant fields. @return array<string, list<string|\Illuminate\Contracts\Validation\ValidationRule>> */
    public function collectRules(): array
    {
        $this->seedSecrets();

        return RuleWalker::collect($this->includedChildren());
    }

    /** Validator attribute labels (->label()) keyed like collectRules(). @return array<string, string> */
    public function collectAttributes(): array
    {
        return RuleWalker::collectAttributes($this->includedChildren());
    }

    /** The fields this form submits, in order — see RuleWalker::fields(). @return list<Field> */
    public function getFields(): array
    {
        return RuleWalker::fields($this->includedChildren());
    }

    /**
     * The children that exist, for the walkers that read the list directly
     * instead of going through toNode(). An excluded field must not contribute
     * a rule (the client never renders the key, so a `required` on it makes the
     * form unsubmittable) nor a ->default() (recordData() ships into page props,
     * leaking a value the author hid).
     *
     * Only the top level needs filtering: everything below descends through
     * StructureWalk, which already carries the verdict, and an excluded
     * container is dropped whole here.
     *
     * @return list<mixed>
     */
    private function includedChildren(): array
    {
        return ChildInclusion::filter($this->children);
    }

    /**
     * Find a Select field by name that has a creatable closure, walking nested children.
     * Returns null when not found.
     */
    public function findCreatableSelect(string $name): ?Select
    {
        $found = self::searchNamed(
            $this->children,
            $name,
            static fn (Field $f): bool => $f instanceof Select && $f->creatableClosure() !== null,
        );

        return $found instanceof Select ? $found : null;
    }

    /**
     * Find a Select field with a query closure by name, walking nested children.
     * Returns null when not found.
     */
    public function findQueryableSelect(string $name): ?Select
    {
        $found = self::searchNamed(
            $this->children,
            $name,
            static fn (Field $f): bool => $f instanceof Select && $f->queryClosure() !== null,
        );

        return $found instanceof Select ? $found : null;
    }

    /**
     * Find a Relation field with a query closure by name, walking nested children.
     * Returns null when not found.
     */
    public function findRelationField(string $name): ?Relation
    {
        $found = self::searchNamed(
            $this->children,
            $name,
            static fn (Field $f): bool => $f instanceof Relation && $f->queryClosure() !== null,
        );

        return $found instanceof Relation ? $found : null;
    }

    /**
     * Find a Daterange field with a disabledRanges closure by name, walking nested children.
     * Returns null when not found.
     */
    public function findDaterangeField(string $name): ?Daterange
    {
        $found = self::searchNamed(
            $this->children,
            $name,
            static fn (Field $f): bool => $f instanceof Daterange && $f->disabledRangesClosure() !== null,
        );

        return $found instanceof Daterange ? $found : null;
    }

    /**
     * Find the embed of $kind on the richtext field named $name, walking nested children.
     * Returns null when not found.
     */
    public function findEmbed(string $name, string $kind): ?Embed
    {
        $found = self::searchField(
            $this->children,
            static fn (Field $f): bool => $f instanceof Richtext
                && $f->name === $name
                && $f->findEmbed($kind) !== null,
        );

        return $found instanceof Richtext ? $found->findEmbed($kind) : null;
    }

    /**
     * Find a liveRegion by name, walking nested children. Same exclusion rule
     * as searchField(): a when(false) subtree must not resolve here, or the
     * live-region endpoint keeps serving content the user never received.
     */
    public function findLiveRegion(string $name): ?LiveRegionBuilder
    {
        $found = self::searchAny(
            $this->children,
            static fn (mixed $c): bool => $c instanceof LiveRegionBuilder && $c->name === $name,
        );

        return $found instanceof LiveRegionBuilder ? $found : null;
    }

    /**
     * Find an Upload field by name, walking nested children.
     * Returns null when not found.
     */
    public function findUploadField(string $name): ?Upload
    {
        $found = self::searchNamed($this->children, $name, static fn (Field $f): bool => $f instanceof Upload);

        return $found instanceof Upload ? $found : null;
    }

    /**
     * Every Upload field on the form, walking nested children.
     *
     * @return list<Upload>
     */
    public function uploadFields(): array
    {
        $out = [];
        foreach (self::collectFields($this->children, static fn (Field $f): bool => $f instanceof Upload) as $field) {
            if ($field instanceof Upload) {
                $out[] = $field;
            }
        }

        return $out;
    }

    /**
     * The field a field endpoint names: a dotted path from a top-level field
     * (`rows.product`, a repeater row's field, row index left out), or a bare
     * name, the first field so named. A dotted name that is no path is looked
     * up whole.
     *
     * @param  list<mixed>  $children
     * @param  callable(Field): bool  $matches
     */
    private static function searchNamed(array $children, string $name, callable $matches): ?Field
    {
        if (str_contains($name, '.')) {
            $path = explode('.', $name);
            foreach ($children as $child) {
                $found = StructureWalk::findPath($child, $path, $matches);
                if ($found !== null) {
                    return $found;
                }
            }
        }

        return self::searchField($children, static fn (Field $f): bool => $f->name === $name && $matches($f));
    }

    /**
     * Depth-first walk of form children, returning the first Field the
     * predicate accepts. Recurses into nested fields and Node containers via
     * StructureWalk.
     *
     * Excluded subtrees are skipped whole: this walk is what the field
     * endpoints (upload, select options/create, relation search) resolve a
     * field by name through, so a when(false) field must be unreachable here
     * or the endpoint stays live for a field that never reached the wire.
     *
     * @param  list<mixed>  $children
     * @param  callable(Field): bool  $matches
     */
    private static function searchField(array $children, callable $matches): ?Field
    {
        $found = self::searchAny(
            $children,
            static fn (mixed $c): bool => $c instanceof Field && $matches($c),
        );

        return $found instanceof Field ? $found : null;
    }

    /**
     * Depth-first collect of every Field the predicate accepts. Recurses into
     * nested fields and Node containers via StructureWalk.
     *
     * @param  list<mixed>  $children
     * @param  callable(Field): bool  $matches
     * @return list<Field>
     */
    private static function collectFields(array $children, callable $matches): array
    {
        $out = [];
        foreach (self::collectAny($children, static fn (mixed $c): bool => $c instanceof Field && $matches($c)) as $field) {
            if ($field instanceof Field) {
                $out[] = $field;
            }
        }

        return $out;
    }

    /**
     * The untyped counterpart of searchField(): the first descendant (of any
     * type — a LiveRegionBuilder is not a Field) the predicate accepts.
     *
     * @param  list<mixed>  $children
     * @param  callable(mixed): bool  $matches
     */
    private static function searchAny(array $children, callable $matches): mixed
    {
        foreach ($children as $child) {
            $found = StructureWalk::find($child, $matches);
            if ($found !== null) {
                return $found;
            }
        }

        return null;
    }

    /**
     * The untyped counterpart of collectFields(): every descendant (of any
     * type) the predicate accepts.
     *
     * @param  list<mixed>  $children
     * @param  callable(mixed): bool  $matches
     * @return list<mixed>
     */
    private static function collectAny(array $children, callable $matches): array
    {
        $out = [];
        foreach ($children as $child) {
            $out = [...$out, ...StructureWalk::collect($child, $matches)];
        }

        return $out;
    }

    public function toNode(): Node
    {
        EmbedFieldCollisions::assertNone($this->includedChildren());
        $this->seedSecrets();
        $this->seedRecordDependents();
        $options = ['name' => $this->name, 'children' => $this->children];

        if ($this->guardUnsaved !== null) {
            $options['guardUnsaved'] = $this->guardUnsaved;
        } elseif (! self::guardUnsavedConfigDefault()) {
            $options['guardUnsaved'] = false;
        }
        if ($this->autosave !== null) {
            $options['autosave'] = $this->autosave->toArray();
        }

        return (new Node('form', $options, $this->name))->when($this->isIncluded());
    }

    /**
     * A secret() password's state ("Set", its preview, whether `required`
     * holds while it is left alone) comes from the raw record, which
     * recordData() strips of it.
     */
    private function seedSecrets(): void
    {
        $children = $this->includedChildren();
        SecretRecord::seed(RecordDefaults::apply($this->record, $children), $children);
    }

    /**
     * Every included liveRegion's initial render and every disabledRanges()
     * daterange's initial ranges use this form's record values; toNode() runs
     * before any child serializes, so seeding here covers every serialization
     * path.
     */
    private function seedRecordDependents(): void
    {
        $children = $this->includedChildren();
        $regions = self::collectLiveRegions($children);
        $dateranges = self::collectDaterangesWithRanges($children);
        if ($regions === [] && $dateranges === []) {
            return;
        }
        $record = $this->recordData();
        foreach ($regions as $region) {
            $region->seedInitialDeps($record);
        }
        foreach ($dateranges as $field) {
            $field->seedInitialDeps($record);
        }
    }

    /**
     * @param  list<mixed>  $children
     * @return list<Daterange>
     */
    private static function collectDaterangesWithRanges(array $children): array
    {
        $out = [];
        $matches = static fn (Field $f): bool => $f instanceof Daterange
            && $f->disabledRangesClosure() !== null;
        foreach (self::collectFields($children, $matches) as $field) {
            if ($field instanceof Daterange) {
                $out[] = $field;
            }
        }

        return $out;
    }

    /**
     * @param  list<mixed>  $children
     * @return list<LiveRegionBuilder>
     */
    private static function collectLiveRegions(array $children): array
    {
        $out = [];
        foreach (self::collectAny($children, static fn (mixed $c): bool => $c instanceof LiveRegionBuilder) as $region) {
            if ($region instanceof LiveRegionBuilder) {
                $out[] = $region;
            }
        }

        return $out;
    }

    /** @return array<string, mixed> */
    public function jsonSerialize(): array
    {
        return $this->toNode()->jsonSerialize();
    }

    /** Panel default; true when no panel is bound — client defaults to guarded. */
    private static function guardUnsavedConfigDefault(): bool
    {
        return CurrentPanel::current()?->unsavedGuard() ?? true;
    }
}
