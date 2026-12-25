<?php

namespace Tbtop\Admin\Support\Skills;

use RuntimeException;

/**
 * The block tbtop:skills keeps in the app's AGENTS.md: one line per installed
 * skill, so an agent sees the skills before it decides whether to load one.
 * Text outside the markers is the app's own and stays byte for byte.
 */
final class AgentsFile
{
    private const string MARK = '<!-- BEGIN tbtop:skills';

    private const string START = self::MARK.': written from the installed tbtop/admin; rerun php artisan tbtop:skills after an upgrade -->';

    private const string END = '<!-- END tbtop:skills -->';

    /** @param  array<string, string>  $skills  skill name => link to its SKILL.md, relative to the agents file */
    public static function block(array $skills, callable $description): string
    {
        $lines = [self::START, '## Skills from tbtop/admin', '', 'Read the matching skill before you change what it covers: each one matches the package version this app uses.', ''];
        foreach ($skills as $name => $link) {
            $text = $description($name);
            $lines[] = "- [{$name}]({$link})".($text === '' ? '' : ': '.$text);
        }
        $lines[] = self::END;

        return implode("\n", $lines)."\n";
    }

    /** $content with the block replaced, or appended after a blank line when it has none. */
    public static function with(string $content, string $block): string
    {
        $start = strpos($content, self::MARK);
        if ($start === false) {
            if ($content === '') {
                return $block;
            }

            return (str_ends_with($content, "\n") ? $content : $content."\n")."\n".$block;
        }
        $end = strpos($content, self::END, $start);
        if ($end === false) {
            throw new RuntimeException('The tbtop:skills block has no end marker; restore it or remove the start marker.');
        }
        $end += strlen(self::END);
        if (($content[$end] ?? '') === "\n") {
            $end++;
        }

        return substr($content, 0, $start).$block.substr($content, $end);
    }

    /** The one-line description from a SKILL.md front matter, or ''. */
    public static function description(string $skillMd): string
    {
        if (! preg_match('/\A---\R(.*?)\R---/s', $skillMd, $front)) {
            return '';
        }
        if (! preg_match('/^description:[ \t]*(.*)$/m', $front[1], $line)) {
            return '';
        }

        return trim(trim($line[1]), '"\'');
    }
}
