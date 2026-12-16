<?php

use Tbtop\Admin\Dsl\Color;
use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Dsl\TableBuilder;

function encodeColumn(Column $col): array
{
    return json_decode(json_encode($col), true);
}

// ---------------------------------------------------------------------------
// Basic serialization
// ---------------------------------------------------------------------------

it('Column: make + label + kind serializes minimal wire shape', function (): void {
    $json = encodeColumn(Column::make('title')->label('Title')->kind('text'));

    expect($json['name'])->toBe('title')
        ->and($json['label'])->toBe('Title')
        ->and($json['kind'])->toBe('text');
});

it('Column: defaults are omitted from wire (sparse serialization)', function (): void {
    $json = encodeColumn(Column::make('title'));

    // Only name must be present; flags with a default value are omitted
    expect($json)->toHaveKey('name')
        ->and($json)->not->toHaveKey('sortable')
        ->and($json)->not->toHaveKey('searchable')
        ->and($json)->not->toHaveKey('toggleable')
        ->and($json)->not->toHaveKey('hiddenByDefault')
        ->and($json)->not->toHaveKey('align')
        ->and($json)->not->toHaveKey('wrap')
        ->and($json)->not->toHaveKey('noWrap')
        ->and($json)->not->toHaveKey('sticky')
        ->and($json)->not->toHaveKey('translatable');
});

it('Column: sortable emits true on wire', function (): void {
    $json = encodeColumn(Column::make('views')->sortable());
    expect($json['sortable'])->toBeTrue();
});

it('Column: searchable emits true on wire', function (): void {
    $json = encodeColumn(Column::make('title')->searchable());
    expect($json['searchable'])->toBeTrue();
});

it('Column: individuallySearchable() emits columnSearchable:true on wire', function (): void {
    $json = encodeColumn(Column::make('title')->individuallySearchable());
    expect($json['columnSearchable'])->toBeTrue();
});

it('Column: toggleable with hiddenByDefault emits both flags', function (): void {
    $json = encodeColumn(Column::make('meta')->toggleable(true, true));

    expect($json['toggleable'])->toBeTrue()
        ->and($json['hiddenByDefault'])->toBeTrue();
});

it('Column: align center emits align', function (): void {
    $json = encodeColumn(Column::make('status')->align('center'));
    expect($json['align'])->toBe('center');
});

it('Column: icon emits name + position', function (): void {
    $json = encodeColumn(Column::make('status')->icon('check', 'left'));
    expect($json['icon'])->toBe(['name' => 'check', 'position' => 'left']);
});

it('Column: width emits string', function (): void {
    $json = encodeColumn(Column::make('views')->width('200px'));
    expect($json['width'])->toBe('200px');
});

it('Column: wrap emits wrap:true', function (): void {
    $json = encodeColumn(Column::make('body')->wrap());
    expect($json['wrap'])->toBeTrue();
});

it('Column: truncate emits wrap:false', function (): void {
    $json = encodeColumn(Column::make('body')->truncate());
    expect($json['wrap'])->toBeFalse();
});

it('Column: sticky emits sticky:true, sticky(false) omits it', function (): void {
    expect(encodeColumn(Column::make('title')->sticky())['sticky'])->toBeTrue()
        ->and(encodeColumn(Column::make('title')->sticky(false)))->not->toHaveKey('sticky');
});

it('Table: leading sticky columns serialize in order', function (): void {
    $table = new TableBuilder('posts')->columns([
        Column::make('id')->sticky(),
        Column::make('title')->sticky(),
        Column::make('status'),
    ]);
    $columns = json_decode(json_encode($table->toNode()), true)['options']['columns'];

    expect(array_map(fn (array $c) => $c['sticky'] ?? false, $columns))->toBe([true, true, false]);
});

it('Table: a sticky column after a scrolling one throws', function (): void {
    new TableBuilder('posts')->columns([
        Column::make('title'),
        Column::make('status')->sticky(),
    ]);
})->throws(InvalidArgumentException::class, 'Column "status": sticky columns must come first in columns().');

it('Table: sticky on a group child throws — the group pins as one column', function (): void {
    new TableBuilder('posts')->columns([
        Column::make('who')->group([Column::make('name')->sticky(), Column::make('email')]),
    ]);
})->throws(InvalidArgumentException::class, 'sticky() goes on the group "who"');

it('Table: a sticky group column leads like any other', function (): void {
    $table = new TableBuilder('posts')->columns([
        Column::make('who')->group([Column::make('name'), Column::make('email')])->sticky(),
        Column::make('status'),
    ]);

    expect(json_decode(json_encode($table->toNode()), true)['options']['columns'][0]['sticky'])->toBeTrue();
});

it('Column: noWrap emits noWrap:true', function (): void {
    $json = encodeColumn(Column::make('reference')->noWrap());
    expect($json['noWrap'])->toBeTrue();
});

it('Column: noWrap(false) omits noWrap from wire', function (): void {
    $json = encodeColumn(Column::make('reference')->noWrap(false));
    expect($json)->not->toHaveKey('noWrap');
});

it('Column: noWrap after truncate wins, dropping wrap from wire', function (): void {
    $json = encodeColumn(Column::make('reference')->truncate()->noWrap());
    expect($json['noWrap'])->toBeTrue()
        ->and($json)->not->toHaveKey('wrap');
});

it('Column: truncate after noWrap wins, dropping noWrap from wire', function (): void {
    $json = encodeColumn(Column::make('reference')->noWrap()->truncate());
    expect($json['wrap'])->toBeFalse()
        ->and($json)->not->toHaveKey('noWrap');
});

it('Column: wrap after noWrap wins, dropping noWrap from wire', function (): void {
    $json = encodeColumn(Column::make('reference')->noWrap()->wrap());
    expect($json['wrap'])->toBeTrue()
        ->and($json)->not->toHaveKey('noWrap');
});

it('Column: lineClamp emits the line count and is absent by default', function (): void {
    expect(encodeColumn(Column::make('excerpt')->lineClamp(2))['lineClamp'])->toBe(2)
        ->and(encodeColumn(Column::make('excerpt')))->not->toHaveKey('lineClamp');
});

it('Column: visibleFrom emits the breakpoint and is absent by default', function (): void {
    expect(encodeColumn(Column::make('views')->visibleFrom('md'))['visibleFrom'])->toBe('md')
        ->and(encodeColumn(Column::make('views')))->not->toHaveKey('visibleFrom');
});

it('Column: visibleFrom rejects an unknown breakpoint', function (): void {
    Column::make('views')->visibleFrom('2xl');
})->throws(InvalidArgumentException::class, 'visibleFrom() takes sm, md, lg or xl');

it('Column: lineClamp below 1 throws', function (): void {
    Column::make('excerpt')->lineClamp(0);
})->throws(InvalidArgumentException::class, 'lineClamp() needs at least 1 line');

it('Column: lineClamp after truncate/noWrap wins, dropping both from wire', function (): void {
    $json = encodeColumn(Column::make('excerpt')->truncate()->noWrap()->lineClamp(3));
    expect($json['lineClamp'])->toBe(3)
        ->and($json)->not->toHaveKey('wrap')
        ->and($json)->not->toHaveKey('noWrap');
});

it('Column: wrap/truncate/noWrap after lineClamp win, dropping lineClamp from wire', function (string $mode): void {
    $json = encodeColumn(Column::make('excerpt')->lineClamp(2)->{$mode}());
    expect($json)->not->toHaveKey('lineClamp');
})->with(['wrap', 'truncate', 'noWrap']);

it('Column: tooltip emits tooltip string', function (): void {
    $json = encodeColumn(Column::make('views')->tooltip('Total views'));
    expect($json['tooltip'])->toBe('Total views');
});

it('Column: tooltip(Closure) does not emit a tooltip key', function (): void {
    $json = encodeColumn(Column::make('views')->tooltip(fn ($row) => $row->title));
    expect(array_key_exists('tooltip', $json))->toBeFalse();
});

it('Column: translatable emits translatable:true', function (): void {
    $json = encodeColumn(Column::make('title')->translatable());
    expect($json['translatable'])->toBeTrue();
});

// ---------------------------------------------------------------------------
// Kind sugar
// ---------------------------------------------------------------------------

it('Column: date() sets kind=date and emits format', function (): void {
    $json = encodeColumn(Column::make('created_at')->date('Y-m-d'));

    expect($json['kind'])->toBe('date')
        ->and($json['format'])->toBe('Y-m-d');
});

it('Column: datetime() sets kind=datetime', function (): void {
    $json = encodeColumn(Column::make('updated_at')->datetime('Y-m-d H:i'));

    expect($json['kind'])->toBe('datetime')
        ->and($json['format'])->toBe('Y-m-d H:i');
});

it('Column: time() sets kind=time and emits format', function (): void {
    $json = encodeColumn(Column::make('published_at')->time('H:i'));

    expect($json['kind'])->toBe('time')
        ->and($json['format'])->toBe('H:i');
});

it('Column: time() without format omits format key', function (): void {
    $json = encodeColumn(Column::make('published_at')->time());

    expect($json['kind'])->toBe('time')
        ->and($json)->not->toHaveKey('format');
});

it('Column: number() sets kind=number and decimals', function (): void {
    $json = encodeColumn(Column::make('amount')->number(2));

    expect($json['kind'])->toBe('number')
        ->and($json['decimals'])->toBe(2);
});

it('Column: money() sets kind=money and currency', function (): void {
    $json = encodeColumn(Column::make('price')->money('USD'));

    expect($json['kind'])->toBe('money')
        ->and($json['currency'])->toBe('USD');
});

it('Column: boolean() sets kind=boolean with icon and color params', function (): void {
    $json = encodeColumn(
        Column::make('published')->boolean('check', 'x', Color::Success, Color::Gray)
    );

    expect($json['kind'])->toBe('boolean')
        ->and($json['boolean']['trueIcon'])->toBe('check')
        ->and($json['boolean']['falseIcon'])->toBe('x')
        ->and($json['boolean']['trueColor'])->toBe('success')
        ->and($json['boolean']['falseColor'])->toBe('gray');
});

it('Column: badge() sets kind=badge with colors map', function (): void {
    $json = encodeColumn(
        Column::make('status')->badge(['draft' => ['color' => 'gray'], 'published' => ['color' => 'success']])
    );

    expect($json['kind'])->toBe('badge')
        ->and($json['badge']['colors'])->toBe(['draft' => 'gray', 'published' => 'success']);
});

it('Column: badge() ships a labels map only when one is given', function (): void {
    $labelled = encodeColumn(
        Column::make('status')->badge(['in_progress' => ['label' => 'In progress', 'color' => 'warning']])
    );
    $plain = encodeColumn(Column::make('status')->badge(['in_progress' => ['color' => 'warning']]));

    expect($labelled['badge'])->toBe([
        'colors' => ['in_progress' => 'warning'],
        'labels' => ['in_progress' => 'In progress'],
    ])->and($plain['badge'])->not->toHaveKey('labels');
});

it('Column: iconMap() sets kind=icon with map', function (): void {
    $json = encodeColumn(
        Column::make('status')->iconMap(['draft' => ['icon' => 'pencil', 'color' => 'gray']])
    );

    expect($json['kind'])->toBe('icon')
        ->and($json['iconMap']['draft'])->toBe(['icon' => 'pencil', 'color' => 'gray']);
});

// ---------------------------------------------------------------------------
// Image column kind + shape variants
// ---------------------------------------------------------------------------

it('Column: image() sets kind=image and omits shape by default', function (): void {
    $json = encodeColumn(Column::make('cover')->image());

    expect($json['kind'])->toBe('image')
        ->and(array_key_exists('shape', $json))->toBeFalse();
});

it('Column: image()->square() emits shape=square', function (): void {
    $json = encodeColumn(Column::make('cover')->image()->square());

    expect($json['kind'])->toBe('image')
        ->and($json['shape'])->toBe('square');
});

it('Column: image()->circular() emits shape=circular', function (): void {
    $json = encodeColumn(Column::make('cover')->image()->circular());

    expect($json['kind'])->toBe('image')
        ->and($json['shape'])->toBe('circular');
});

it('Column: square()->circular() is last-wins (circular)', function (): void {
    $json = encodeColumn(Column::make('cover')->image()->square()->circular());

    expect($json['shape'])->toBe('circular');
});

it('Column: image() alt is omitted by default', function (): void {
    $json = encodeColumn(Column::make('cover')->image());

    expect(array_key_exists('alt', $json))->toBeFalse();
});

it('Column: image()->alt() emits the alt string', function (): void {
    $json = encodeColumn(Column::make('cover')->image()->alt('Avatar'));

    expect($json['alt'])->toBe('Avatar');
});

// ---------------------------------------------------------------------------
// Color column kind + shape variants
// ---------------------------------------------------------------------------

it('Column: color() sets kind=color and omits shape by default', function (): void {
    $json = encodeColumn(Column::make('brand')->color());

    expect($json['kind'])->toBe('color')
        ->and(array_key_exists('shape', $json))->toBeFalse();
});

it('Column: color()->square() emits shape=square', function (): void {
    $json = encodeColumn(Column::make('brand')->color()->square());

    expect($json['kind'])->toBe('color')
        ->and($json['shape'])->toBe('square');
});

it('Column: color()->rounded() emits shape=rounded', function (): void {
    $json = encodeColumn(Column::make('brand')->color()->rounded());

    expect($json['kind'])->toBe('color')
        ->and($json['shape'])->toBe('rounded');
});

it('Column: color()->circular() emits shape=circular', function (): void {
    $json = encodeColumn(Column::make('brand')->color()->circular());

    expect($json['shape'])->toBe('circular');
});

it('Column: color() last shape call wins (rounded then square)', function (): void {
    $json = encodeColumn(Column::make('brand')->color()->rounded()->square());

    expect($json['shape'])->toBe('square');
});

// ---------------------------------------------------------------------------
// Link column kind
// ---------------------------------------------------------------------------

it('Column: link() sets kind=link and omits the link meta key when no options passed', function (): void {
    $json = encodeColumn(Column::make('view')->link(fn ($row) => '/x'));

    expect($json['kind'])->toBe('link')
        ->and(array_key_exists('link', $json))->toBeFalse();
});

it('Column: link() with external:true emits link.external', function (): void {
    $json = encodeColumn(Column::make('view')->link(fn ($row) => '/x', external: true));

    expect($json['link'])->toBe(['external' => true]);
});

it('Column: link() with icon emits link.icon', function (): void {
    $json = encodeColumn(Column::make('view')->link(fn ($row) => '/x', icon: 'external-link'));

    expect($json['link'])->toBe(['icon' => 'external-link']);
});

it('Column: link() with external and icon emits both', function (): void {
    $json = encodeColumn(
        Column::make('view')->link(fn ($row) => '/x', external: true, icon: 'external-link')
    );

    expect($json['link'])->toBe(['external' => true, 'icon' => 'external-link']);
});

it('Column: link() url closure does NOT appear in jsonSerialize() output', function (): void {
    $json = encodeColumn(Column::make('view')->link(fn ($row) => '/x'));

    expect($json)->not->toHaveKey('linkResolver')
        ->and($json)->not->toHaveKey('url');
});

it('Column: linkResolver() returns the closure passed to link()', function (): void {
    $resolver = fn ($row) => '/x';
    $col = Column::make('view')->link($resolver);

    expect($col->linkResolver())->toBe($resolver);
});

it('Column: linkResolver() is null when link() was not called', function (): void {
    expect(Column::make('view')->linkResolver())->toBeNull();
});

// ---------------------------------------------------------------------------
// Emphasized
// ---------------------------------------------------------------------------

it('Column: emphasized() serializes emphasized=true', function (): void {
    $json = encodeColumn(Column::make('name')->emphasized());

    expect($json['emphasized'])->toBeTrue();
});

it('Column: emphasized(false) and default both omit the emphasized key', function (): void {
    expect(encodeColumn(Column::make('name')))->not->toHaveKey('emphasized')
        ->and(encodeColumn(Column::make('name')->emphasized(false)))->not->toHaveKey('emphasized');
});

it('Column: muted() and uppercase() serialize their flags and are omitted by default', function (): void {
    $json = encodeColumn(Column::make('type')->muted()->uppercase());

    expect($json['muted'])->toBeTrue()
        ->and($json['uppercase'])->toBeTrue()
        ->and(encodeColumn(Column::make('type')))->not->toHaveKey('muted')
        ->and(encodeColumn(Column::make('type')))->not->toHaveKey('uppercase');
});

// ---------------------------------------------------------------------------
// Color enum
// ---------------------------------------------------------------------------

it('Color: enum values serialize to lowercase strings', function (): void {
    expect(Color::Success->value)->toBe('success')
        ->and(Color::Danger->value)->toBe('danger')
        ->and(Color::Warning->value)->toBe('warning')
        ->and(Color::Info->value)->toBe('info')
        ->and(Color::Gray->value)->toBe('gray')
        ->and(Color::Primary->value)->toBe('primary');
});

// ---------------------------------------------------------------------------
// hidden() / visible()
// ---------------------------------------------------------------------------

it('Column: hidden() column excluded from TableBuilder serialization', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([
            Column::make('title')->label('Title'),
            Column::make('secret')->hidden(),
        ])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    $names = array_column($json['options']['columns'], 'name');

    expect($names)->toBe(['title'])
        ->and($names)->not->toContain('secret');
});

it('Column: visible(Closure false) column excluded from TableBuilder serialization', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([
            Column::make('title'),
            Column::make('secret')->visible(fn () => false),
        ])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    $names = array_column($json['options']['columns'], 'name');

    expect($names)->not->toContain('secret');
});

it('Column: visible(Closure true) column included in TableBuilder serialization', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([
            Column::make('title'),
            Column::make('extra')->visible(fn () => true),
        ])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    $names = array_column($json['options']['columns'], 'name');

    expect($names)->toContain('extra');
});

it('Column: a gated-out column is neither searchable nor sortable', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([
            Column::make('title')->searchable()->sortable()->individuallySearchable(),
            Column::make('salary')->visible(fn () => false)->searchable()->sortable()->individuallySearchable(),
            Column::make('email')->hidden()->searchable()->sortable()->individuallySearchable(),
        ])
        ->query(fn () => null);

    expect($table->searchableFields())->toBe(['title'])
        ->and($table->sortableColumnNames())->toBe(['title'])
        ->and($table->individuallySearchableColumns())->toBe(['title']);
});

// ---------------------------------------------------------------------------
// Normalization in columns()
// ---------------------------------------------------------------------------

it('Column: columns() accepts Column instances directly', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([Column::make('title')->label('Title')])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['columns'][0]['name'])->toBe('title');
});

it('Column: columns() normalizes legacy array syntax', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns([['name' => 'title', 'label' => 'Title', 'kind' => 'text']])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['columns'][0]['name'])->toBe('title');
});

it('Column: columns() normalizes shorthand sugar', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns(['title' => 'Title'])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['columns'][0]['name'])->toBe('title')
        ->and($json['options']['columns'][0]['label'])->toBe('Title');
});

// ---------------------------------------------------------------------------
// Pagination
// ---------------------------------------------------------------------------

it('TableBuilder: paginate() emits pagination in wire options', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns(['title' => 'Title'])
        ->paginate(50, [10, 25, 50, 100])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['pagination'])->toBe([
        'perPage' => 50,
        'options' => [10, 25, 50, 100],
    ]);
});

it('TableBuilder: default pagination emits defaults when paginate() not called', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns(['title' => 'Title'])
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['pagination'])->toBe([
        'perPage' => 25,
        'options' => [10, 25, 50, 100],
    ]);
});

it('TableBuilder: simplePagination() marks the pagination spec simple', function (): void {
    $s = new S;
    $table = $s->table('posts')
        ->columns(['title' => 'Title'])
        ->paginate(10, [10, 20])
        ->simplePagination()
        ->query(fn () => null);

    $json = json_decode(json_encode($table->toNode()), true);
    expect($json['options']['pagination'])->toBe([
        'perPage' => 10,
        'options' => [10, 20],
        'simple' => true,
    ]);
});

// ---------------------------------------------------------------------------
// Editable columns
// ---------------------------------------------------------------------------

it('Column: toggle() emits editable.as=boolean and kind=boolean', function (): void {
    $json = encodeColumn(
        Column::make('published')->toggle()->onSave(fn ($r, $v) => null)
    );

    expect($json['kind'])->toBe('boolean')
        ->and($json['editable']['as'])->toBe('boolean')
        ->and($json['editable'])->not->toHaveKey('constraints');
});

it('Column: textInput() + rules() emit editable.as=text with constraints', function (): void {
    $json = encodeColumn(
        Column::make('title')->textInput()->rules('required|max:200')->onSave(fn ($r, $v) => null)
    );

    expect($json['kind'])->toBe('text')
        ->and($json['editable']['as'])->toBe('text')
        ->and($json['editable']['constraints']['required'])->toBeTrue()
        ->and($json['editable']['constraints']['max'])->toBe(200);
});

it('Column: selectColumn() + options() emit editable.as=select with options and kind=select', function (): void {
    $json = encodeColumn(
        Column::make('status')
            ->selectColumn()
            ->options([
                ['value' => 'draft', 'label' => 'Draft'],
                ['value' => 'published', 'label' => 'Published'],
            ])
            ->rules('required|in:draft,published')
            ->onSave(fn ($r, $v) => null)
    );

    expect($json['kind'])->toBe('select')
        ->and($json['editable']['as'])->toBe('select')
        ->and($json['editable']['options'])->toBe([
            ['value' => 'draft', 'label' => 'Draft'],
            ['value' => 'published', 'label' => 'Published'],
        ])
        ->and($json['editable']['constraints']['required'])->toBeTrue();
});

it('Column: selectColumn() normalizes non-string option values to strings', function (): void {
    $json = encodeColumn(
        Column::make('priority')
            ->selectColumn()
            ->options([
                ['value' => 1, 'label' => 'Low'],
                ['value' => 2, 'label' => 'High'],
            ])
            ->onSave(fn ($r, $v) => null)
    );

    expect($json['editable']['options'])->toBe([
        ['value' => '1', 'label' => 'Low'],
        ['value' => '2', 'label' => 'High'],
    ]);
});

it('Column: selectColumn() without options() omits the options key', function (): void {
    $json = encodeColumn(
        Column::make('status')->selectColumn()->onSave(fn ($r, $v) => null)
    );

    expect($json['editable']['as'])->toBe('select')
        ->and($json['editable'])->not->toHaveKey('options');
});

it('Column: selectColumn() without onSave() throws when added to a table via columns()', function (): void {
    $s = new S;

    expect(fn () => $s->table('posts')
        ->columns([
            Column::make('status')->selectColumn()->options([['value' => 'a', 'label' => 'A']]),
        ])
        ->query(fn () => null)
    )->toThrow(InvalidArgumentException::class, 'requires ->onSave()');
});

it('Column: onSave closure does NOT appear in jsonSerialize() output', function (): void {
    $json = encodeColumn(
        Column::make('published')->toggle()->onSave(fn ($r, $v) => null)
    );

    expect($json)->not->toHaveKey('onSaveClosure')
        ->and($json)->not->toHaveKey('onSave');
});

it('Column: editRuleEntries() returns the rules passed via rules()', function (): void {
    $col = Column::make('title')->textInput()->rules('required|max:200')->onSave(fn ($r, $v) => null);

    expect($col->editRuleEntries())->toBe(['required', 'max:200']);
});

it('Column: non-editable column has no editable key in wire output', function (): void {
    $json = encodeColumn(Column::make('title')->kind('text'));

    expect($json)->not->toHaveKey('editable');
});

it('Column: toggle() without onSave() throws when added to a table via columns()', function (): void {
    $s = new S;

    expect(fn () => $s->table('posts')
        ->columns([
            Column::make('published')->toggle(),
        ])
        ->query(fn () => null)
    )->toThrow(InvalidArgumentException::class, 'requires ->onSave()');
});

it('Column: numberInput() + step() emit editable.as=number with input.step and kind=number', function (): void {
    $json = encodeColumn(
        Column::make('price')->numberInput()->step('0.01')->onSave(fn ($r, $v) => null)
    );

    expect($json['kind'])->toBe('number')
        ->and($json['editable'])->toBe(['as' => 'number', 'input' => ['step' => 0.01]]);
});

it('Column: numberInput() keeps an explicitly set kind and step() accepts a number or "any"', function (): void {
    $json = encodeColumn(Column::make('qty')->kind('text')->numberInput()->step('any'));

    expect($json['kind'])->toBe('text')
        ->and($json['editable']['input']['step'])->toBe('any')
        ->and(fn () => Column::make('qty')->step('lots'))->toThrow(InvalidArgumentException::class);
});

it('Column: prefix()/suffix() serialize display nodes at column level for any kind', function (): void {
    $s = new S;
    $json = encodeColumn(Column::make('price')->number(2)->prefix('$')->suffix($s->displayText('USD')->variant('muted')));

    expect($json['prefix']['kind'])->toBe('displayText')
        ->and($json['prefix']['options']['content'])->toBe('$')
        ->and($json['suffix']['kind'])->toBe('displayText')
        ->and($json['suffix']['options']['content'])->toBe('USD')
        ->and($json['suffix']['options']['variant'])->toBe('muted')
        ->and($json)->not->toHaveKey('editable');
});

it('Column: prefix() rejects a nested Field', function (): void {
    $s = new S;

    expect(fn () => Column::make('price')->prefix($s->text('other')))
        ->toThrow(InvalidArgumentException::class, 'Column "price" prefix() received field "other"');
});

// ---------------------------------------------------------------------------
// formatUsing() + editable is a silent no-op — rejected at serialization
// ---------------------------------------------------------------------------

it('Column: formatUsing() combined with an editable column throws at serialization', function (): void {
    $col = Column::make('price')
        ->numberInput()
        ->formatUsing(fn ($v) => $v)
        ->onSave(fn ($r, $v) => null);

    expect(fn () => encodeColumn($col))
        ->toThrow(InvalidArgumentException::class, 'formatting an inline-editable cell is unsupported, use affixes (prefix/suffix) instead');
});

it('Column: formatUsing() alone serializes fine', function (): void {
    $json = encodeColumn(Column::make('price')->kind('number')->formatUsing(fn ($v) => $v));

    expect($json)->not->toHaveKey('editable');
});

it('Column: editable alone (no formatUsing) serializes fine', function (): void {
    $json = encodeColumn(Column::make('price')->numberInput()->onSave(fn ($r, $v) => null));

    expect($json['editable']['as'])->toBe('number');
});

// ---------------------------------------------------------------------------
// step() requires numberInput() — rejected at serialization
// ---------------------------------------------------------------------------

it('Column: step() without numberInput() throws at serialization', function (): void {
    $col = Column::make('qty')->step(0.01);

    expect(fn () => encodeColumn($col))
        ->toThrow(InvalidArgumentException::class, 'step() requires numberInput()');
});

it('Column: step() with numberInput() serializes fine', function (): void {
    $json = encodeColumn(Column::make('qty')->numberInput()->step(0.01)->onSave(fn ($r, $v) => null));

    expect($json['editable']['input']['step'])->toBe(0.01);
});

it('Column: step() rejects zero, negative, and non-numeric values', function (): void {
    expect(fn () => Column::make('qty')->step(0))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step(-1))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step('-0.5'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step('0'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step('not-a-number'))->toThrow(InvalidArgumentException::class);
});

it('Column: step() accepts a positive int, float, numeric string, or "any"', function (): void {
    expect(fn () => Column::make('qty')->step(1))->not->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step(0.5))->not->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step('0.01'))->not->toThrow(InvalidArgumentException::class)
        ->and(fn () => Column::make('qty')->step('any'))->not->toThrow(InvalidArgumentException::class);
});

// ---------------------------------------------------------------------------
// description
// ---------------------------------------------------------------------------

it('Column: static description serializes on the column def', function (): void {
    $json = encodeColumn(Column::make('title')->description('Headline'));

    expect($json['description'])->toBe('Headline');
});

it('Column: description(Closure) does not emit a description key', function (): void {
    $json = encodeColumn(Column::make('title')->description(fn ($row) => $row->title));

    expect(array_key_exists('description', $json))->toBeFalse();
});

// ---------------------------------------------------------------------------
// group
// ---------------------------------------------------------------------------

it('Column: group serializes kind and nested columns', function (): void {
    $json = encodeColumn(
        Column::make('car')->label('Авто')->group([
            Column::make('car_name')->emphasized(),
            Column::make('car_plate')->muted(),
        ])
    );

    expect($json['name'])->toBe('car')
        ->and($json['label'])->toBe('Авто')
        ->and($json['kind'])->toBe('group')
        ->and($json['columns'])->toHaveCount(2)
        ->and($json['columns'][0])->toMatchArray(['name' => 'car_name', 'emphasized' => true])
        ->and($json['columns'][1])->toMatchArray(['name' => 'car_plate', 'muted' => true]);
});

it('Column: empty group throws at serialize', function (): void {
    expect(fn () => encodeColumn(Column::make('car')->group([])))
        ->toThrow(InvalidArgumentException::class, 'car');
});

it('Column: nested group throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->group([
            Column::make('inner')->group([Column::make('leaf')]),
        ])
    ))->toThrow(InvalidArgumentException::class, 'inner');
});

it('Column: individuallySearchable on a group child throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->group([
            Column::make('car_name')->individuallySearchable(),
        ])
    ))->toThrow(InvalidArgumentException::class, 'car_name');
});

it('Column: editable on a group parent throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->textInput()->onSave(fn () => null)->group([
            Column::make('car_name'),
        ])
    ))->toThrow(InvalidArgumentException::class, 'car');
});

it('Column: editable on a group child throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->group([
            Column::make('car_name')->textInput()->onSave(fn () => null),
        ])
    ))->toThrow(InvalidArgumentException::class, 'car_name');
});

it('Column: copyable on a group parent throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->copyable()->group([
            Column::make('car_name'),
        ])
    ))->toThrow(InvalidArgumentException::class, 'car');
});

it('Column: duplicate leaf name vs a top-level column throws', function (): void {
    expect(fn () => (new TableBuilder('posts'))->columns([
        Column::make('title'),
        Column::make('car')->group([
            Column::make('title'),
        ]),
    ]))->toThrow(InvalidArgumentException::class, 'title');
});

it('Column: searchable child appears in searchableFields', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('car')->group([
                Column::make('car_name')->searchable(),
                Column::make('car_plate'),
            ]),
        ]);

    expect($table->searchableFields())->toBe(['car_name']);
});

it('Column: searchable group parent includes every child name, not the parent', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('car')->searchable()->group([
                Column::make('car_name'),
                Column::make('car_plate'),
            ]),
        ]);

    expect($table->searchableFields())->toBe(['car_name', 'car_plate']);
});

it('Column: sortable() on a group parent throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->sortable()->group([Column::make('car_name')])
    ))->toThrow(InvalidArgumentException::class, 'car');
});

it('Column: individuallySearchable() on a group parent throws at serialize', function (): void {
    expect(fn () => encodeColumn(
        Column::make('car')->individuallySearchable()->group([Column::make('car_name')])
    ))->toThrow(InvalidArgumentException::class, 'car');
});

it('Column: sortable group child joins sortableColumnNames, the parent does not', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('title')->sortable(),
            Column::make('car')->group([
                Column::make('car_name')->sortable(),
                Column::make('car_plate'),
            ]),
        ]);

    expect($table->sortableColumnNames())->toBe(['title', 'car_name']);
});

it('Column: a hidden group keeps its sortable children off the whitelist', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('car')->hidden()->group([Column::make('car_name')->sortable()]),
        ]);

    expect($table->sortableColumnNames())->toBe([]);
});

it('Column: findColumn() finds a group child so its sortBy() override applies', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('car')->group([Column::make('car_name')->sortable()->sortBy('cars.name')]),
        ]);

    expect($table->findColumn('car_name')?->sortByField())->toBe('cars.name');
});

it('Column: translatable group child joins translatableColumns and serializes', function (): void {
    $table = (new TableBuilder('posts'))
        ->columns([
            Column::make('car')->group([Column::make('car_name')->translatable()]),
        ]);

    expect($table->translatableColumns())->toBe(['car_name'])
        ->and(encodeColumn(Column::make('car')->group([Column::make('car_name')->sortable()->translatable()]))['columns'][0])
        ->toMatchArray(['name' => 'car_name', 'sortable' => true]);
});
