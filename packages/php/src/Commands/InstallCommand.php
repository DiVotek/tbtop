<?php

namespace Tbtop\Admin\Commands;

use Illuminate\Console\Command;
use Tbtop\Admin\Panels\PanelConfig;
use Tbtop\Admin\Panels\PanelRegistry;

/**
 * Publishes the host-side wiring the admin panel needs to render.
 *
 * The panel renders through the host's own Inertia setup, on a dedicated entry
 * rather than the host's main one: the panel bundle is large (the richtext
 * chunk alone is ~270KB) and a public frontend should not pay for it. That
 * isolation is the whole reason three files are published instead of one
 * delegate component — an entry, the root view that loads it, and the
 * stylesheet the entry imports.
 *
 * Only new files are written. Two pieces of wiring live in files this package
 * does not own — the Vite input list and the panel's rootView — so they are
 * reported as manual steps instead of being patched in. Rewriting a host's
 * build config from a package is how installers silently break projects.
 */
class InstallCommand extends Command
{
    protected $signature = 'admin:install
        {--force : Overwrite files that already exist}
        {--auth : Also publish sign-in, password reset, profile and email verification pages for one panel}
        {--profile : Also publish only the profile page, for a host that signs users in itself}
        {--2fa : Also publish the auth pages with two-factor sign-in: the challenge page and the user-table migration}
        {--panel= : The panel --auth, --2fa or --profile targets, required when several are registered}';

    protected $description = 'Publish the host wiring for the admin panel: root view, JS entry, and stylesheet.';

    /**
     * Stub basename => path relative to the host application root.
     *
     * @var array<string, string>
     */
    private const array FILES = [
        'admin.blade.php.stub' => 'resources/views/admin.blade.php',
        'admin.tsx.stub' => 'resources/js/admin.tsx',
        'admin.css.stub' => 'resources/css/admin.css',
    ];

    private const string PANEL_DOCS = 'https://docs.tbtop.dev/docs/getting-started/panel';

    public function handle(): int
    {
        $destination = null;
        $login = $this->option('auth') || $this->option('2fa');
        if ($login || $this->option('profile')) {
            $destination = $this->authTarget();
            if ($destination === null) {
                return self::FAILURE;
            }
        }

        $this->publishFiles();

        $pages = $this->option('2fa') ? AuthScaffold::TWO_FACTOR : ($login ? AuthScaffold::PAGES : AuthScaffold::PROFILE);
        $auth = $destination === null ? null : (new AuthScaffold($destination[0], $destination[1], $pages))->publish((bool) $this->option('force'));
        if ($auth !== null && $this->option('2fa')) {
            $auth->publishTwoFactorMigration();
        }
        if ($auth !== null) {
            $this->reportAuth($auth);
        }

        $this->manualSteps();
        if ($auth !== null) {
            $this->authSteps($auth, $login, (bool) $this->option('2fa'));
        }

        return self::SUCCESS;
    }

    /** Writes each stub in FILES, leaving existing files alone unless --force, and reports both lists. */
    private function publishFiles(): void
    {
        $written = [];
        $skipped = [];

        foreach (self::FILES as $stub => $relative) {
            $target = base_path($relative);

            if (file_exists($target) && ! $this->option('force')) {
                $skipped[] = $relative;

                continue;
            }

            $directory = dirname($target);
            if (! is_dir($directory)) {
                mkdir($directory, 0755, true);
            }

            file_put_contents($target, $this->stub($stub));
            $written[] = $relative;
        }

        foreach ($written as $relative) {
            $this->components->info("Published: {$relative}");
        }

        foreach ($skipped as $relative) {
            $this->components->warn("Exists, left untouched: {$relative} (use --force to overwrite)");
        }
    }

    /** @return ?array{PanelConfig, AuthTarget} the panel --auth or --profile targets and where its pages go; null after printing why there is none */
    private function authTarget(): ?array
    {
        $panels = PanelRegistry::fromConfig()->all();
        $panel = $this->authPanel($panels);
        if ($panel === null) {
            return null;
        }
        $target = AuthTarget::for($panel, $panels);
        if ($target->conflict !== null) {
            $this->components->error("Panel [{$target->conflict}] already discovers or serves pages from {$target->relative()}, where panel [{$panel->getId()}]'s auth pages would go.");
            $this->line('  Give panel ['.$panel->getId().'] a discovery root outside every other panel\'s, or register its auth pages by hand.');

            return null;
        }

        return [$panel, $target];
    }

    /** @param  array<string, PanelConfig>  $panels */
    private function authPanel(array $panels): ?PanelConfig
    {
        $id = $this->option('panel');
        if (is_string($id) && $id !== '') {
            if (! isset($panels[$id])) {
                $this->components->error("Unknown panel [{$id}]. Registered: ".implode(', ', array_keys($panels)).'.');

                return null;
            }

            return $panels[$id];
        }
        if ($panels === []) {
            $this->noPanelHint();

            return null;
        }
        if (count($panels) > 1) {
            $this->components->error('Several panels: pass --panel=<id>');

            return null;
        }

        return array_values($panels)[0];
    }

    private function noPanelHint(): void
    {
        $this->components->error('No panel registered: add one to tbtop-admin.panels before --auth, --2fa or --profile.');
        $this->line('  List your panel class in config/tbtop-admin.php:');
        $this->line("       'panels' => [\\App\\Admin\\AdminPanel::class],");
        $this->line('  Writing the panel class: '.self::PANEL_DOCS);
    }

    private function reportAuth(AuthScaffold $auth): void
    {
        foreach ($auth->written as $relative) {
            $this->components->info("Published: {$relative}");
        }
        foreach ($auth->existing as $relative) {
            $this->components->warn("Exists, left untouched: {$relative} (use --force to overwrite)");
        }
        foreach ($auth->clashes as $clash) {
            $this->components->warn("Skipped: {$clash} — delete it to use the scaffold");
        }
    }

    private function authSteps(AuthScaffold $auth, bool $login, bool $twoFactor): void
    {
        $step = 7;
        if ($login) {
            $this->loginSteps($auth->panel, $step++);
        }
        if ($twoFactor) {
            $this->twoFactorSteps($step++);
        }
        if (! $auth->isDiscovered()) {
            $this->newLine();
            $dir = dirname($auth->target->relative());
            $in = str_starts_with($dir, 'app/') ? "app_path('".substr($dir, 4)."')" : "base_path('{$dir}')";
            $this->line("  {$step}. Panel [{$auth->panel->getId()}] does not discover {$dir}; register the published pages:");
            $this->line("       ->discoverPages(in: {$in}, for: '".substr($auth->namespace(), 0, -strlen('\\Auth'))."')");
        }
    }

    private function loginSteps(PanelConfig $panel, int $step): void
    {
        $login = '/'.trim($panel->getPrefix(), '/').'/login';
        $this->newLine();
        $this->line("  {$step}. Send guests to the panel login (bootstrap/app.php, inside withMiddleware) — without it a guest gets a 500:");
        $this->line("       \$middleware->redirectGuestsTo(fn () => \\Tbtop\\Admin\\Auth\\LoginPage::currentUrl() ?? '{$login}');");
        $this->line('     LoginPage::currentUrl() is the login of the panel the request belongs to; the fallback serves routes outside panels.');
        $this->line('     EmailVerificationPage holds back users whose model implements MustVerifyEmail until they confirm their email; other users never see it.');
    }

    private function twoFactorSteps(int $step): void
    {
        $this->newLine();
        $this->line("  {$step}. Install the TOTP and QR code libraries, run the published migration, and hide the secrets on the user model:");
        $this->line('       composer require pragmarx/google2fa bacon/bacon-qr-code && php artisan migrate');
        $this->line("       protected \$hidden = [..., 'two_factor_secret', 'two_factor_recovery_codes'];");
        $this->line('     Users turn it on from the profile page; the login then asks for the code.');
    }

    private function stub(string $name): string
    {
        return (string) file_get_contents(__DIR__.'/../../stubs/install/'.$name);
    }

    private function manualSteps(): void
    {
        $this->newLine();
        $this->components->warn('Steps that remain, in files this package does not own:');
        $this->newLine();

        $this->line('  1. Add the admin entry to the Vite input list (vite.config.js or vite.config.ts): keep your inputs and append \'resources/js/admin.tsx\'');
        $this->line("       input: ['resources/css/app.css', 'resources/js/app.js', 'resources/js/admin.tsx'],");
        $this->newLine();

        $this->line('  2. Point the panel at the published root view:');
        $this->line("       ->rootView('admin')");
        $this->newLine();

        $this->line('  3. Make sure the host compiles Tailwind v4 (the client ships a Tailwind source, not built CSS):');
        $this->line('       npm install -D tailwindcss @tailwindcss/vite   # and add tailwindcss() to the Vite plugins');
        $this->newLine();

        $this->line('  4. Install the client package and rebuild:');
        $this->line('       npm install @tbtop/inertia-admin && npm run build');
        $this->newLine();

        $this->line('  5. If the web middleware group has no Inertia middleware (a Blade-only host, or no frontend at all), add it to the panel instead:');
        $this->line("       ->middleware(['web', \\App\\Http\\Middleware\\HandleInertiaRequests::class])   # php artisan inertia:middleware creates it");
        $this->line('     A page that overrides middleware() replaces that stack, so list it there too, including the sign-in and password reset pages;');
        $this->line('     without it the page gets no validation errors or shared props (a failed sign-in shows no message),');
        $this->line('     and the next visit to a panel page reloads the whole page.');
        $this->newLine();

        $this->line('  6. Give coding agents the skill for this version (Laravel Boost picks it up on its own):');
        $this->line('       php artisan tbtop:skills   # writes .agents/skills/tbtop-admin and lists it in AGENTS.md');
    }
}
