# Agent skills

`skills/<name>/` holds agent skills for apps that use these packages, versioned with the module and
embedded in it. An app installs them, together with the skills of its panel packages, with:

```sh
laravel skills:install          # writes or updates .agents/skills/<name>/ and the list in AGENTS.md
laravel skills:install --check  # CI: fails when an installed skill or the list is missing or out of date
```

The list is a block between `<!-- BEGIN skills:install … -->` and `<!-- END skills:install -->`: one
line per skill with its description, so an agent sees every skill without loading one. Text outside
the markers is the app's own. The list reads the `description:` line of each SKILL.md front matter,
so keep it on one line. `--agents path` names another file; `--agents ""` skips it.

Rerun it after `go get -u`. Installed folders carry a `.installed-by-skills-install` marker; the
command replaces only those, so the app's own skills stay as they are.

A panel package ships its skills by implementing `admin.SkillsPackage` (`Skills() fs.FS`, one folder
per skill with a SKILL.md), usually from an embedded `skills/` folder.
