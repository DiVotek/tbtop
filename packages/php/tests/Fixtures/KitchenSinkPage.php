<?php

namespace Tbtop\Admin\Tests\Fixtures;

use Illuminate\Support\Facades\Gate;
use Tbtop\Admin\Actions\ActionCtx;
use Tbtop\Admin\Actions\Effects;
use Tbtop\Admin\Dsl\Actions\CreateAction;
use Tbtop\Admin\Dsl\Actions\EditAction;
use Tbtop\Admin\Dsl\Actions\ExportAction;
use Tbtop\Admin\Dsl\Actions\ViewAction;
use Tbtop\Admin\Dsl\Color;
use Tbtop\Admin\Dsl\Column;
use Tbtop\Admin\Dsl\Cond;
use Tbtop\Admin\Dsl\Fields\Embed;
use Tbtop\Admin\Dsl\Node;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Dsl\Summary;
use Tbtop\Admin\Dsl\Tab;
use Tbtop\Admin\Pages\Page;

/**
 * Exercises every DSL surface for the wire-grammar contract test.
 * Serialization snapshot lives in contracts/fixtures/kitchen-sink.json.
 */
class KitchenSinkPage extends Page
{
    public static function path(): string
    {
        return 'kitchen-sink';
    }

    public function view(S $s): Node
    {
        Gate::define('kitchen-sink-edit', fn (?object $user): bool => true);

        return $s->stack([
            $s->displayText('Kitchen sink')->variant('heading'),
            $s->displayText('Every node kind the PHP DSL can emit.')->variant('muted'),
            $s->displayDivider(),
            $s->section([
                'title' => 'Display primitives',
                'description' => 'Read-only render blocks for detail/show pages.',
                'icon' => 'monitor',
                'collapsible' => true,
                'columns' => 2,
            ], [
                $s->displayValue('active')->badge(['active' => ['label' => 'Active', 'color' => Color::Success]]),
                $s->displayValue(true)->boolean(trueColor: Color::Success),
                $s->displayValue('shipped')->icon(['shipped' => ['icon' => 'truck', 'color' => 'success']]),
                $s->displayValue(12345)->money('USD'),
                $s->displayValue('2024-03-15 10:30:00')->date('Y-m-d'),
                $s->displayValue(1234.5)->number(2),
                $s->displayValue(null)->field('title'),
                $s->displayImage('/img/cover.png')->alt('Cover')->caption('Figure 1'),
                $s->displayImage('/img/avatar.png')->circular(),
                $s->displayImage('/img/thumb.png')->square(),
                $s->displayImage('/files/report.pdf')->asLink(),
                $s->displayRichtext([
                    'root' => [
                        'children' => [
                            [
                                'children' => [
                                    ['detail' => 0, 'format' => 0, 'mode' => 'normal', 'style' => '', 'text' => 'Hello', 'type' => 'text', 'version' => 1],
                                ],
                                'direction' => 'ltr', 'format' => '', 'indent' => 0, 'type' => 'paragraph', 'version' => 1,
                            ],
                        ],
                        'direction' => 'ltr', 'format' => '', 'indent' => 0, 'type' => 'root', 'version' => 1,
                    ],
                ]),
                $s->displayKeyValue(['SKU' => 'A-1', 'Weight' => '2kg']),
            ]),
            $s->grid(['cols' => ['sm' => 1, 'md' => 2, 'lg' => 4]], [
                $s->stat('Revenue')->value(42)->delta('+8%', 'up')
                    ->icon('dollar-sign')->tooltip('Monthly revenue')->url('/admin/orders')
                    ->hiddenIf('period', '=', 'all')->toNode(),
                $s->stat('Signups')->value(fn (array $params): int => 7)
                    ->params([
                        $s->select('range')->set('options', [
                            ['value' => '7d', 'label' => '7 days'],
                            ['value' => '30d', 'label' => '30 days'],
                        ])->default('7d'),
                    ])
                    ->toNode(),
                $s->chart('byMonth', 'line', [
                    'data' => [['month' => 'Jan', 'count' => 3]],
                    'series' => [['dataKey' => 'count', 'label' => 'Posts']],
                    'xKey' => 'month',
                ])->toNode(),
                $s->chart('byStatus', 'donut', ['nameKey' => 'status'])
                    ->query(fn () => [])
                    ->hiddenIf('view', '!=', 'status')
                    ->toNode(),
                $s->chart('byInterval', 'bar', ['xKey' => 'period'])
                    ->query(fn () => [])
                    ->params([
                        $s->select('interval')->set('options', [
                            ['value' => 'day', 'label' => 'Day'],
                            ['value' => 'week', 'label' => 'Week'],
                            ['value' => 'month', 'label' => 'Month'],
                        ])->default('day'),
                        $s->date('from'),
                    ])
                    ->toNode(),
            ]),
            $s->section([
                'title' => 'Recently updated',
                'url' => 'https://example.com/changelog',
                'openUrlInNewTab' => true,
                'actions' => [
                    $s->action('openRecent')->label('Open pages')->url('/admin/pages')->link(),
                ],
            ], [
                $s->list('recent')->items(fn (): array => [
                    ['title' => 'Home', 'meta' => '2h', 'url' => '/admin/pages/1', 'openUrlInNewTab' => true],
                    $s->listItem('About')->color('success')->url('/admin/pages/2'),
                ])->toNode(),
            ]),
            $s->section([
                'title' => 'Form',
                'icon' => ['name' => 'file-text', 'position' => 'right'],
                'aside' => $s->displayText('Fill every field to see full validation coverage.')->variant('muted'),
            ], [
                $s->form('post', [
                    $s->text('title')->label('Title')->prefix('Post')->suffix('title')
                        ->required()->rules('max:200')->columnSpan(['sm' => 1, 'md' => 2]),
                    $s->otp('auth_code')->label('Code')->length(6)->rules('digits:6'),
                    $s->textarea('body')->label('Body')
                        ->helperText('Supports Markdown.')->tooltip('Write the post body here.'),
                    $s->number('rating')->suffix('stars')->step(0.01)
                        ->rules('integer|min:0|max:5')->columnStart(2),
                    $s->boolean('published'),
                    $s->radio('priority')->label('Priority')->inline()->options([
                        ['value' => 'low', 'label' => 'Low', 'description' => 'No rush'],
                        ['value' => 'high', 'label' => 'High', 'description' => 'Time sensitive', 'disabled' => true],
                    ]),
                    $s->radio('archived')->label('Archived')->boolean(),
                    $s->date('publishedAt')->hiddenIf('published', '=', false),
                    $s->daterange('promo_window')->label('Promo window')
                        ->dependsOn('title')
                        ->disabledRanges(fn (array $deps): array => [
                            ['from' => null, 'to' => '2026-01-31'],
                            ['from' => '2026-06-10', 'to' => '2026-06-20'],
                            // Record seeds title = 'Hello', so the serialized
                            // open-end range must start on 2026-12-01.
                            [
                                'from' => ($deps['title'] ?? '') === 'Hello' ? '2026-12-01' : '2026-11-01',
                                'to' => null,
                            ],
                        ]),
                    $s->time('opensAt')->label('Opening time')->minuteStep(15),
                    $s->time('closesAt')->label('Closing time')->seconds()->secondStep(5),
                    $s->text('video_url')->inputMode('url')->hiddenIf('type', '!=', 'video'),
                    $s->text('company_name')->label('Company name')->requiredIf('type', '=', 'company'),
                    $s->text('caption')->disabledIf(
                        Cond::all(Cond::eq('status', 'archived'), Cond::empty('published_at'))
                    ),
                    $s->select('role')->prefix('Role')->set('options', [
                        ['value' => 'admin', 'label' => 'Admin'],
                    ])->rules('in:admin,editor'),
                    $s->select('permissions')->options([
                        ['value' => 'read', 'label' => 'Read'],
                        ['value' => 'write', 'label' => 'Write'],
                        ['value' => 'delete', 'label' => 'Delete'],
                    ])->multiple()->rules('in:read,write,delete')
                        ->creatable(
                            fields: [$s->text('name')->label('Permission name')->required()],
                            using: fn (array $v): array => ['value' => $v['name'], 'label' => $v['name']],
                        ),
                    $s->select('car_id')->searchable()->options([
                        [
                            'value' => 12,
                            'label' => 'Toyota Camry',
                            'display' => [
                                'image' => 'https://cdn.example.com/cars/12.jpg',
                                'subtitle' => 'Sedan · AA1234BB · black',
                            ],
                        ],
                        ['value' => 13, 'label' => 'No car'],
                    ]),
                    $s->select('plan')->options([
                        [
                            'value' => 'pro',
                            'label' => 'Pro — $49/mo',
                            'display' => ['html' => '<b>Pro</b> <s>$99</s> $49/mo'],
                        ],
                    ]),
                    $s->text('intro')->translatable(),
                    $s->slug('slug')->set('fromField', 'title')->rules(['regex:/^[a-z0-9-]+$/']),
                    $s->richtext('content')->set('placeholder', 'Start typing…')->images()->embeds([
                        Embed::make('callout')->label('Callout')->icon('info')->summary('title')->fields([
                            $s->text('title')->required(),
                            $s->textarea('text'),
                        ]),
                    ]),
                    $s->upload('attachment')->label('Attachment')
                        ->disk('public')->directory('docs')->visibility('public')
                        ->accept('image/*')->maxSize(5 * 1024 * 1024)
                        ->convertTo('webp')->quality(80)
                        ->cropAspects(['16:9', 'free'])->cropCircle(),
                    $s->upload('gallery')->label('Gallery')
                        ->disk('public')->directory('gallery')
                        ->accept('image/*')->maxSize(5 * 1024 * 1024)
                        ->multiple()->maxFiles(5)->reorderable(),
                    $s->relation('category_id')
                        ->labelKey('name')
                        ->searchable()
                        ->query(fn () => null)
                        ->creatable([$s->text('name')->label('Name')->required()]),
                    $s->repeater('sections')->rules('array|max:10')->minItems(1)->defaultItems(2)->set('fields', [
                        $s->text('heading')->required(),
                        $s->textarea('text'),
                    ]),
                    $s->repeater('menu')->collapsible()->summary('label')->set('fields', [
                        $s->text('label')->required(),
                        $s->repeater('children')->collapsible()->summary('label')->set('fields', [
                            $s->text('label')->required(),
                        ]),
                    ]),
                    $s->checkboxlist('tags')->options([
                        ['value' => 'news', 'label' => 'News'],
                        ['value' => 'guide', 'label' => 'Guide'],
                    ])->rules('array'),
                    $s->togglebuttons('visibility')->options([
                        ['value' => 'public', 'label' => 'Public'],
                        ['value' => 'private', 'label' => 'Private'],
                    ])->rules('in:public,private'),
                    $s->togglebuttons('channels')->options([
                        ['value' => 'email', 'label' => 'Email'],
                        ['value' => 'sms', 'label' => 'SMS'],
                    ])->multiple()->rules('array'),
                    $s->slider('score')->min(0)->max(10)->step(1)->rules('min:0|max:10'),
                    $s->liveRegion('titlePreview')
                        ->dependsOn('title')
                        ->render(fn (array $deps, S $r) => [
                            $r->displayText($deps['title'] ?? 'No title yet')->variant('muted'),
                        ]),
                    $s->actionsRow([
                        $s->action('save')->label('Save')->color('primary')
                            ->keybinding('mod+s')->submit(),
                        $s->action('cancel')->label('Cancel')->url('/admin/posts'),
                    ]),
                ])->record(['title' => 'Hello'])->autosave('saveDraft', idle: 15, max: 90)->onSubmit(fn () => Effects::make()),
            ]),
            $s->tabs([
                ['name' => 'main', 'label' => 'Main', 'body' => $s->displayText('Tab body')->variant('subheading'), 'icon' => 'star', 'badge' => '3', 'active' => true],
                ['name' => 'more', 'label' => 'More', 'body' => $s->displayText('Second tab')->variant('muted')],
                ['name' => 'grid', 'label' => 'Grid', 'children' => [
                    $s->displayText('Left')->variant('body'),
                    $s->displayText('Right')->variant('body'),
                ], 'columns' => 2],
            ], ['name' => 'content']),
            $s->table('posts')
                ->columns([
                    Column::make('title')->label('Title')->kind('text')->sticky()->individuallySearchable()->noWrap()->description('Headline'),
                    'views' => 'Views',
                    Column::make('published_at')->time('H:i')->label('Published time'),
                    Column::make('cover')->image()->circular()->alt('Avatar'),
                    Column::make('brand_color')->color()->rounded()->label('Color')->visibleFrom('md'),
                    Column::make('excerpt')->label('Excerpt')->lineClamp(2)->export(label: 'Summary', enabled: false),
                    Column::make('amount')->money('USD')->summarize(Summary::sum('Total'), Summary::count(), Summary::using(fn () => 'n/a', label: 'Note')),
                    Column::make('status')->badge(['in_progress' => ['label' => 'In progress', 'color' => 'warning']]),
                    Column::make('published')
                        ->label('Published')
                        ->toggle()
                        ->onSave(fn ($record, $value) => Effects::make()->refreshTable('posts')),
                    Column::make('title_edit')
                        ->label('Title (editable)')
                        ->textInput()
                        ->rules('required|max:200')
                        ->onSave(fn ($record, $value) => null),
                    Column::make('status_edit')
                        ->label('Status (editable)')
                        ->selectColumn()
                        ->options([
                            ['value' => 'draft', 'label' => 'Draft'],
                            ['value' => 'published', 'label' => 'Published'],
                        ])
                        ->rules('required|in:draft,published')
                        ->onSave(fn ($record, $value) => null),
                    Column::make('price')
                        ->label('Price (editable)')
                        ->numberInput()
                        ->step('0.01')
                        ->suffix('USD')
                        ->rules('required|numeric|min:0')
                        ->onSave(fn ($record, $value) => null),
                    Column::make('rank')->number()->prefix('#')->label('Rank'),
                    Column::make('view')
                        ->label('View')
                        ->link(fn ($row) => '/admin/posts/'.data_get($row, 'id'), external: true, icon: 'external-link'),
                    Column::make('car')->label('Авто')->group([
                        Column::make('car_name')->emphasized(),
                        Column::make('car_plate')->muted(),
                    ]),
                ])
                ->searchable(['title'])
                ->filters([
                    $s->inFilter('status')->options([
                        ['value' => 'draft', 'label' => 'Draft'],
                        ['value' => 'published', 'label' => 'Published'],
                    ]),
                ])
                ->deferFilters()
                ->poll(30)
                ->filtersIn('inline')
                ->filtersFormColumns(2)
                ->searchPlaceholder('Search posts…')
                ->columnToggle(false)
                ->emptyState('No posts yet', 'Create your first post to get started.', 'file-text')
                ->headerActions([
                    $s->action('createPost')->label('New post')->icon('pencil')->url('/admin/posts/create'),
                    ExportAction::make($s, filename: 'posts'),
                ])
                ->recordUrl(fn () => '/admin/posts/1')
                ->openRecordUrlInNewTab()
                ->defaultSort('views', 'desc')
                ->reorderable('sort_order')
                ->groups('views', collapsed: true)
                ->tabs([
                    Tab::make('all'),
                    Tab::make('published')->label('Published')
                        ->icon('check')->tooltip('Published posts')
                        ->description('Live posts visible to readers')
                        ->query(fn ($q) => $q->where('published', true))
                        ->count(),
                ])
                ->rowActions([
                    $s->action('edit')->label('Edit')->icon('pencil')->tooltip('Edit this record')
                        ->hiddenIf('published', '=', true)
                        ->authorize('kitchen-sink-edit')
                        ->handle(fn () => Effects::make(), needs: ['row']),
                    $s->action('delete')->label('Delete')->color('danger')->icon('trash')
                        ->disabledIf('locked', 'truthy')
                        ->confirm('Delete?', 'No undo.')
                        ->handle(fn () => Effects::make(), needs: ['row']),
                ])
                ->bulkActions([
                    $s->action('bulk-delete')->label('Delete selected')
                        ->hiddenIf('role', '=', 'manager')
                        ->handle(fn () => Effects::make(), needs: ['selection']),
                ])
                ->simplePagination()
                ->query(fn () => null)
                ->toNode(),
            $s->actionsRow([
                $s->action('info')->label('About')->modal('About', $s->displayText('Modal body')->variant('muted'))->size('sm')->outlined(),
                $s->action('details')->label('Details')->modal('Details', null, 'More info')->modalWidth('4xl')->slideOver(),
                $s->action('copy')->label('Copy')->custom('clipboard', ['text' => 'hi'])->link(),
                // Prebuilt edit-in-place: exercises the modal query/queryNeeds wire
                // shape so the contract gate covers a modal+query action spec.
                EditAction::make(
                    $s,
                    form: $s->form('editPost', [
                        $s->text('title')->label('Title')->required()->rules('max:200'),
                        $s->boolean('published')->label('Published'),
                    ]),
                    loadUsing: fn () => ['title' => 'Hello', 'published' => true],
                    saveUsing: fn () => Effects::make(),
                    title: 'Edit post',
                ),
                // Halts the still-open modal with a validation-style message.
                $s->action('validate')->label('Validate')->modal('Validate', $s->stack([
                    $s->action('runValidation')->label('Check')->color('primary')
                        ->handle(fn () => Effects::make()->haltModal('Title is required.'), needs: ['form']),
                ])),
                // Prebuilt create-in-modal: exercises the record-default + inner
                // store action wire shape (no query — form data reaches the
                // client via the normal collectedForms() prop path).
                CreateAction::make(
                    $s,
                    form: $s->form('createPost', [
                        $s->text('title')->label('Title')->required(),
                    ]),
                    storeUsing: fn (ActionCtx $ctx): Effects => Effects::make(),
                    defaultRecord: ['title' => ''],
                ),
                // Prebuilt read-only detail modal: exercises query + a
                // close-only actionsRow with field()-bound displayValue nodes.
                ViewAction::make(
                    $s,
                    loadUsing: fn () => ['title' => 'Hello'],
                    render: fn () => $s->displayValue(null)->field('title'),
                ),
            ]),
            $s->collapsible(['label' => 'Advanced options'], [
                $s->text('meta_title')->label('Meta title'),
            ]),
            $s->aside([
                $s->text('sidebar_note')->label('Note'),
            ]),
            $s->actionGroup('Publish actions', [
                $s->action('publish')->label('Publish')->url('/admin/posts/publish'),
                $s->action('preview')->label('Preview')->url('/admin/posts/preview')->openUrlInNewTab(),
                $s->action('archive')->label('Archive')
                    ->handle(fn () => Effects::make(), needs: ['row']),
            ]),
            $s->flex([$s->text('flex_a'), $s->text('flex_b')], direction: 'row', justify: 'between', align: 'center', gap: 4, wrap: true),
            $s->row([
                $s->logo(),
                $s->navMenu(),
                $s->spacer(),
                $s->localeSwitcher(),
                $s->notifications(),
                $s->userMenu(),
            ], ['gap' => 2, 'class' => 'items-center']),
            $s->flex([
                $s->unsavedIndicator(),
                $s->unsavedIndicator('Custom label'),
            ]),
        ]);
    }
}
