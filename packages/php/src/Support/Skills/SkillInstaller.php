<?php

namespace Tbtop\Admin\Support\Skills;

use Illuminate\Filesystem\Filesystem;

/**
 * Copies the agent skills the package ships (resources/boost/skills, the folder
 * Laravel Boost also reads) into an app's skills folder, matched to the
 * installed version. A folder the command wrote carries a marker; one without
 * it is the app's own skill and is never changed.
 */
final class SkillInstaller
{
    public const string MARKER = '.installed-by-tbtop-skills';

    private const string MARKER_TEXT = "Written by php artisan tbtop:skills from the installed tbtop/admin.\nRerun it after an upgrade; edits here are replaced.\n";

    public function __construct(private readonly Filesystem $files = new Filesystem) {}

    /** The folder of the package's skills, one subfolder per skill. */
    public static function source(): string
    {
        return dirname(__DIR__, 5).'/resources/boost/skills';
    }

    /** @return array<string, string> skill name => its folder in the package */
    public function skills(): array
    {
        $skills = [];
        if (! $this->files->isDirectory(self::source())) {
            return $skills;
        }
        foreach ($this->files->directories(self::source()) as $dir) {
            if ($this->files->exists($dir.'/SKILL.md')) {
                $skills[basename($dir)] = $dir;
            }
        }
        ksort($skills);

        return $skills;
    }

    /** missing, outdated, current or own (the app's folder, or a file in the way: left alone). */
    public function state(string $from, string $target): string
    {
        if (! $this->files->isDirectory($target)) {
            return $this->files->exists($target) ? 'own' : 'missing';
        }
        if (! $this->files->exists($target.'/'.self::MARKER)) {
            return 'own';
        }
        $installed = $this->contents($target);
        unset($installed[self::MARKER]);

        return $installed === $this->contents($from) ? 'current' : 'outdated';
    }

    public function write(string $from, string $target): void
    {
        $this->files->deleteDirectory($target);
        $this->files->ensureDirectoryExists($target);
        $this->files->put($target.'/'.self::MARKER, self::MARKER_TEXT);
        foreach ($this->contents($from) as $relative => $body) {
            $this->files->ensureDirectoryExists(dirname($target.'/'.$relative));
            $this->files->put($target.'/'.$relative, $body);
        }
    }

    /**
     * Marked folders in $dir that the package no longer ships.
     *
     * @param  list<string>  $shipped
     * @return list<string>
     */
    public function stale(string $dir, array $shipped): array
    {
        if (! $this->files->isDirectory($dir)) {
            return [];
        }
        $stale = [];
        foreach ($this->files->directories($dir) as $folder) {
            if (! in_array(basename($folder), $shipped, true) && $this->files->exists($folder.'/'.self::MARKER)) {
                $stale[] = basename($folder);
            }
        }

        return $stale;
    }

    public function remove(string $target): void
    {
        $this->files->deleteDirectory($target);
    }

    /** @return array<string, string> relative path => contents, sorted */
    private function contents(string $dir): array
    {
        $out = [];
        foreach ($this->files->allFiles($dir, true) as $file) {
            $out[str_replace('\\', '/', $file->getRelativePathname())] = $file->getContents();
        }
        ksort($out);

        return $out;
    }
}
