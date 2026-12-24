<?php

use Illuminate\Support\Facades\File;
use Tbtop\Admin\Support\Skills\SkillInstaller;
use Tbtop\Admin\Tests\TestCase;

uses(TestCase::class);

// Everything goes under one scratch folder in the testbench app, removed after each test.
const SKILLS_SCRATCH = 'storage/framework/testing/tbtop-skills';

function skillsArgs(array $extra = []): array
{
    return ['--dir' => SKILLS_SCRATCH.'/.agents/skills', '--agents' => SKILLS_SCRATCH.'/AGENTS.md', ...$extra];
}

beforeEach(fn () => File::ensureDirectoryExists(base_path(SKILLS_SCRATCH)));
afterEach(fn () => File::deleteDirectory(base_path(SKILLS_SCRATCH)));

it('installs the shipped skill, lists it in AGENTS.md and keeps the app text around the list', function () {
    $agents = base_path(SKILLS_SCRATCH.'/AGENTS.md');
    File::put($agents, "# My app\n\nOur own rules.");

    $this->artisan('tbtop:skills', skillsArgs(['--check' => true]))->assertFailed();
    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();

    $installed = base_path(SKILLS_SCRATCH.'/.agents/skills/tbtop-admin');
    expect(File::get($installed.'/SKILL.md'))->toBe(File::get(SkillInstaller::source().'/tbtop-admin/SKILL.md'))
        ->and(File::exists($installed.'/'.SkillInstaller::MARKER))->toBeTrue();
    expect(File::get($agents))
        ->toStartWith("# My app\n\nOur own rules.\n\n<!-- BEGIN tbtop:skills")
        ->toContain('- [tbtop-admin](.agents/skills/tbtop-admin/SKILL.md): Where each part of the tbtop/admin PHP DSL')
        ->toEndWith("<!-- END tbtop:skills -->\n");

    $this->artisan('tbtop:skills', skillsArgs(['--check' => true]))->assertSuccessful();
});

it('replaces an edited copy, keeps the app\'s own skill and removes one the package stopped shipping', function () {
    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();
    $skills = base_path(SKILLS_SCRATCH.'/.agents/skills');

    File::put($skills.'/tbtop-admin/SKILL.md', 'edited');
    $this->artisan('tbtop:skills', skillsArgs(['--check' => true]))->assertFailed();
    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();
    expect(File::get($skills.'/tbtop-admin/SKILL.md'))->not->toBe('edited');

    File::ensureDirectoryExists($skills.'/gone');
    File::put($skills.'/gone/'.SkillInstaller::MARKER, '');
    File::ensureDirectoryExists($skills.'/mine');
    File::put($skills.'/mine/SKILL.md', 'mine');
    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();
    expect(File::isDirectory($skills.'/gone'))->toBeFalse()
        ->and(File::get($skills.'/mine/SKILL.md'))->toBe('mine');
});

it('leaves AGENTS.md alone with an empty --agents and stops on a broken block', function () {
    $agents = base_path(SKILLS_SCRATCH.'/AGENTS.md');
    File::put($agents, "<!-- BEGIN tbtop:skills: x -->\n");

    $this->artisan('tbtop:skills', skillsArgs(['--agents' => '']))->assertSuccessful();
    expect(File::get($agents))->toBe("<!-- BEGIN tbtop:skills: x -->\n");
    $this->artisan('tbtop:skills', skillsArgs())->assertFailed()->expectsOutputToContain('no end marker');
});

it('does not list a same-named skill of the app\'s own in AGENTS.md', function () {
    $skills = base_path(SKILLS_SCRATCH.'/.agents/skills');
    File::ensureDirectoryExists($skills.'/tbtop-admin');
    File::put($skills.'/tbtop-admin/SKILL.md', "---\nname: tbtop-admin\ndescription: Mine.\n---\n");

    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();
    expect(File::get(base_path(SKILLS_SCRATCH.'/AGENTS.md')))->not->toContain('tbtop-admin/SKILL.md');
});

it('takes an absolute --dir as given', function () {
    $dir = base_path(SKILLS_SCRATCH.'/elsewhere');

    $this->artisan('tbtop:skills', skillsArgs(['--dir' => $dir]))->assertSuccessful();
    expect(File::exists($dir.'/tbtop-admin/SKILL.md'))->toBeTrue()
        ->and(File::get(base_path(SKILLS_SCRATCH.'/AGENTS.md')))->toContain('(elsewhere/tbtop-admin/SKILL.md)');
});

it('takes an absolute --agents as given', function () {
    $agents = base_path(SKILLS_SCRATCH.'/docs/AGENTS.md');
    File::ensureDirectoryExists(dirname($agents));

    $this->artisan('tbtop:skills', skillsArgs(['--agents' => $agents]))->assertSuccessful();
    expect(File::get($agents))->toContain('(../.agents/skills/tbtop-admin/SKILL.md)');
});

it('creates the folder of a custom --agents file', function () {
    $this->artisan('tbtop:skills', skillsArgs(['--agents' => SKILLS_SCRATCH.'/new/AGENTS.md']))->assertSuccessful();
    expect(File::exists(base_path(SKILLS_SCRATCH.'/new/AGENTS.md')))->toBeTrue();
});

it('leaves a file in the way of a skill folder alone', function () {
    $skills = base_path(SKILLS_SCRATCH.'/.agents/skills');
    File::ensureDirectoryExists($skills);
    File::put($skills.'/tbtop-admin', 'a file');

    $this->artisan('tbtop:skills', skillsArgs())->assertSuccessful();
    expect(File::get($skills.'/tbtop-admin'))->toBe('a file');
});
