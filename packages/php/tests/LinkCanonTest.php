<?php

use Tbtop\Admin\CommandPalette\Command;
use Tbtop\Admin\Dsl\S;
use Tbtop\Admin\Dsl\Stat;
use Tbtop\Admin\Navigation\NavItem;
use Tbtop\Admin\Notifications\NotificationAction;

dataset('removed link aliases', [
    'NavItem::newTab' => [fn () => NavItem::make('Docs')->newTab()],
    'Command::openInNewTab' => [fn () => Command::make('GitHub')->openInNewTab()],
    'NotificationAction::openInNewTab' => [fn () => NotificationAction::make('View')->openInNewTab()],
    'Stat::openInNewTab' => [fn () => Stat::make('Posts')->openInNewTab()],
    'ActionBuilder::visit' => [fn () => (new S)->action('a')->visit('/x')],
]);

it('the removed link aliases are gone', function (Closure $alias) {
    expect($alias)->toThrow(Error::class, 'Call to undefined method');
})->with('removed link aliases');

it('section rejects the removed action option', function () {
    expect(fn () => (new S)->section(['title' => 'Pages', 'action' => ['label' => 'Open pages', 'url' => '/admin/pages']], []))
        ->toThrow(InvalidArgumentException::class, "section 'action' was removed in 0.10");
});

it('Action url() is order-independent', function () {
    $flagFirst = (new S)->action('a')->openUrlInNewTab()->url('/x')->toNode()->options['spec'];
    $urlFirst = (new S)->action('a')->url('/x')->openUrlInNewTab()->toNode()->options['spec'];

    expect($flagFirst)->toBe($urlFirst)
        ->and($flagFirst)->toBe(['type' => 'visit', 'href' => '/x', 'newTab' => true]);
});
