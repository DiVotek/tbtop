<?php

namespace Tbtop\Admin;

use Illuminate\Contracts\Debug\ExceptionHandler;
use Illuminate\Foundation\Exceptions\Handler;
use Illuminate\Http\RedirectResponse;
use Illuminate\Http\Request;
use Spatie\LaravelPackageTools\Package;
use Spatie\LaravelPackageTools\PackageServiceProvider;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\HttpKernel\Exception\HttpException;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Commands\CachePagesCommand;
use Tbtop\Admin\Commands\ClearCachedPagesCommand;
use Tbtop\Admin\Commands\InstallCommand;
use Tbtop\Admin\Commands\MakePageCommand;
use Tbtop\Admin\Commands\MakeResourceCommand;
use Tbtop\Admin\Commands\RegenerateMediaCommand;
use Tbtop\Admin\Commands\SkillsCommand;
use Tbtop\Admin\Http\PanelErrorPage;
use Tbtop\Admin\Mcp\CallSession;
use Tbtop\Admin\Panels\CurrentPanel;
use Tbtop\Admin\Panels\PanelRegistry;

class AdminServiceProvider extends PackageServiceProvider
{
    public function configurePackage(Package $package): void
    {
        $package
            ->name('tbtop-admin')
            ->hasConfigFile()
            ->hasMigrations([
                '2026_01_01_000001_create_tbtop_media_folders_table',
                '2026_01_01_000002_create_tbtop_media_table',
                '2026_01_01_000003_add_metadata_to_tbtop_media_table',
                '2026_01_01_000004_add_dimensions_to_tbtop_media_table',
            ])
            ->runsMigrations()
            ->hasRoute('admin')
            ->hasTranslations()
            ->hasCommand(CachePagesCommand::class)
            ->hasCommand(ClearCachedPagesCommand::class)
            ->hasCommand(MakePageCommand::class)
            ->hasCommand(MakeResourceCommand::class)
            ->hasCommand(InstallCommand::class)
            ->hasCommand(RegenerateMediaCommand::class)
            ->hasCommand(SkillsCommand::class);
    }

    public function packageRegistered(): void
    {
        $this->app->singleton(PanelRegistry::class, static fn (): PanelRegistry => PanelRegistry::fromConfig());
        $this->app->scoped(CallSession::class, static fn (): CallSession => CallSession::make());
    }

    public function packageBooted(): void
    {
        $this->registerPanelErrorRenderer();
    }

    /**
     * A 404 raised while a panel is bound (a page's own findOrFail, an unknown
     * sub-route) renders the `admin/error` page inside that panel's chrome.
     * Laravel converts ModelNotFoundException to NotFoundHttpException before
     * consulting renderables, so one type covers both. Requests outside a
     * panel, and JSON clients (the table/select/upload endpoints), fall
     * through to the app's own handler untouched.
     */
    private function registerPanelErrorRenderer(): void
    {
        $this->callAfterResolving(ExceptionHandler::class, static function (ExceptionHandler $handler): void {
            if (! $handler instanceof Handler) {
                return;
            }
            $handler->renderable(static function (NotFoundHttpException $e, Request $request): ?Response {
                $panel = CurrentPanel::current();
                if ($panel === null || $request->expectsJson()) {
                    return null;
                }

                return PanelErrorPage::notFound($request, $panel);
            });
            // An expired session fails CSRF before auth runs; for logout that is the goal already reached.
            $handler->renderable(static function (HttpException $e, Request $request): ?RedirectResponse {
                if ($e->getStatusCode() !== 419 || ! $request->routeIs('tbtop.*.logout')) {
                    return null;
                }

                return redirect('/'.trim((string) $request->route()?->getPrefix(), '/'));
            });
        });
    }
}
