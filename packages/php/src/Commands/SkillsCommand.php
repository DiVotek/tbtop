<?php

namespace Tbtop\Admin\Commands;

use Illuminate\Console\Command;
use Illuminate\Filesystem\Filesystem;
use RuntimeException;
use Tbtop\Admin\Support\Skills\AgentsFile;
use Tbtop\Admin\Support\Skills\SkillInstaller;

/**
 * Installs the agent skills tbtop/admin ships into the app and lists them in
 * AGENTS.md, matched to the installed version. Laravel Boost reads the same
 * folder (resources/boost/skills), so `boost:install` is the other way in.
 */
class SkillsCommand extends Command
{
    protected $signature = 'tbtop:skills
        {--check : Write nothing; fail when a skill or the AGENTS.md list is missing or out of date (for CI)}
        {--dir=.agents/skills : The skills folder, relative to the app root}
        {--agents=AGENTS.md : The agents file that lists the skills; empty leaves it alone}';

    protected $description = 'Write or update the agent skills of tbtop/admin in .agents/skills, listed in AGENTS.md';

    public function handle(SkillInstaller $installer): int
    {
        $dir = $this->skillsDir();
        $skills = $installer->skills();
        if ($skills === []) {
            $this->components->error('No skills in '.SkillInstaller::source().': the tbtop/admin install is incomplete.');

            return self::FAILURE;
        }
        $stale = [];
        foreach ($skills as $name => $from) {
            $target = $dir.'/'.$name;
            $state = $installer->state($from, $target);
            if ($state === 'own') {
                $this->components->warn("{$target} is the app's own skill (no ".SkillInstaller::MARKER.'): left as it is and not listed.');
                unset($skills[$name]);
            } elseif ($state !== 'current' && $this->option('check')) {
                $stale[] = $name;
            } elseif ($state !== 'current') {
                $installer->write($from, $target);
                $this->components->info(($state === 'missing' ? 'Installed ' : 'Updated ').$target);
            }
        }
        $stale = [...$stale, ...$this->removeStale($installer, $dir, array_keys($installer->skills()))];

        try {
            if ($this->syncAgentsFile($skills, $dir)) {
                $stale[] = (string) $this->option('agents');
            }
        } catch (RuntimeException $e) {
            $this->components->error($e->getMessage());

            return self::FAILURE;
        }

        if ($stale !== []) {
            $this->components->error('Out of date: '.collect($stale)->sort()->implode(', ').'; run php artisan tbtop:skills.');

            return self::FAILURE;
        }
        if ($this->option('check')) {
            $this->components->info('Skills are up to date.');
        }

        return self::SUCCESS;
    }

    /** The skills folder: --dir from the app root; empty is the default. */
    private function skillsDir(): string
    {
        $option = (string) $this->option('dir');

        return self::appPath($option === '' ? '.agents/skills' : $option);
    }

    /** $path under the app root, or as given when absolute. */
    private static function appPath(string $path): string
    {
        return preg_match('#^([a-zA-Z]:)?[/\\\\]#', $path) === 1 ? rtrim($path, '/\\') : base_path($path);
    }

    /**
     * Removes marked copies the package no longer ships; with --check only returns their names.
     *
     * @param  list<string>  $shipped
     * @return list<string>
     */
    private function removeStale(SkillInstaller $installer, string $dir, array $shipped): array
    {
        $names = $installer->stale($dir, $shipped);
        if ($this->option('check')) {
            return $names;
        }
        foreach ($names as $name) {
            $installer->remove($dir.'/'.$name);
            $this->components->info("Removed {$dir}/{$name}: the package no longer ships it.");
        }

        return [];
    }

    /**
     * Writes the skills block of the agents file; with --check only reports whether it is stale.
     *
     * @param  array<string, string>  $skills
     */
    private function syncAgentsFile(array $skills, string $dir): bool
    {
        $option = (string) $this->option('agents');
        if ($option === '') {
            return false;
        }
        $files = new Filesystem;
        $path = self::appPath($option);
        $links = [];
        foreach (array_keys($skills) as $name) {
            $links[$name] = self::relative(dirname($path), $dir.'/'.$name.'/SKILL.md');
        }
        $block = AgentsFile::block($links, fn (string $name): string => AgentsFile::description($files->get($skills[$name].'/SKILL.md')));
        $current = $files->exists($path) ? $files->get($path) : '';
        $next = AgentsFile::with($current, $block);
        if ($next === $current) {
            return false;
        }
        if ($this->option('check')) {
            return true;
        }
        $files->ensureDirectoryExists(dirname($path));
        $files->put($path, $next);
        $this->components->info("Updated the skills list in {$option}");

        return false;
    }

    /** $to as a path from the folder $from, with forward slashes. */
    private static function relative(string $from, string $to): string
    {
        $parts = fn (string $path): array => array_values(array_filter(explode('/', str_replace('\\', '/', $path)), fn (string $p): bool => $p !== ''));
        $a = $parts($from);
        $b = $parts($to);
        $common = 0;
        while ($common < count($a) && $common < count($b) && $a[$common] === $b[$common]) {
            $common++;
        }

        return implode('/', [...array_fill(0, count($a) - $common, '..'), ...array_slice($b, $common)]);
    }
}
