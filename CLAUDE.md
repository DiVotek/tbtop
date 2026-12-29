# Tabletop Admin

Admin pages written in a PHP DSL (`S` builder: fluent, page-first, no resource classes), serialized to StructureNode
JSON, shipped as Inertia props and rendered by a React client. **No Livewire.** Laravel owns
the backend (auth, validation, queues, DB), the DSL owns page composition, the client owns
rendering. Not built, so don't assume it: registration, passkeys, CSV import, cross-model record
search, multi-tenancy, a PHP API for table URL state (it is client-only). Open work:
`docs/backlog.md` (it lags the code; verify a "gap" against source).

- `packages/php/` → `tbtop/admin` (composer): DSL, HTTP controllers, auth base pages, media.
- `packages/client/` → `@tbtop/inertia-admin` (npm): the React interpreter.
- `packages/contracts/` → `structure.schema.json` + `fixtures/kitchen-sink.json`, the wire contract.
- `apps/demo/` → the reference consumer; `app/Admin/Pages/` shows real DSL usage.

## Where code goes

| You're adding… | It goes in… | Because… |
|---|---|---|
| A page, table, form, action | `apps/demo/app/Admin/Pages/` or the consumer app | Pages are authored in PHP, per request |
| A field **type** | `packages/php/src/Dsl/Fields/` + `packages/client/src/fields/` + schema, one PR | Builder, component and grammar entry, or it's broken |
| An app-specific field | the app: `registerBlock`/`defineFieldClient` + `S::register` (demo: `Rating`) | Don't edit the packages for one app |
| Validation | PHP (Laravel rules), always | PHP is the security boundary; client zod is on-blur UX only |
| Queue, job, notification, auth method, DB | plain Laravel in the consumer app | Don't reinvent the backend in the DSL |
| Rendering / interactivity | `packages/client/src/` | The client owns the screen |
| A new effect | **don't** — use a `custom` client handler or a server redirect | The effect set in `Actions/Effects.php` is closed |

If you can't place it from this table, ask.

## Judgment the gates can't make

- **Check before you build:** `grep -ril <name> docs/ai/api/` (generated from source, CI-gated).
  Most "missing" features exist; read `docs/ai/*.md` for the gotchas.
- **Wire changes:** the Contract, FieldKindParity, ApiReference and WiringDocsParity tests tell
  you how to regenerate. After `UPDATE_FIXTURES=1`, read the diff — an unexpected change means
  you broke the wire shape.
- **Docs:** write the docblock, not a doc page; `docs/ai/api/` is generated. Gotchas and worked
  examples go in the hand-written `docs/ai/*.md`.
- **Transport:** persistence → Inertia (`router.post`, errors bag + flash); sub-page
  interactivity (table refetch, charts, async select, upload) → plain JSON endpoints.
- **Tree traversal:** reuse `Dsl/StructureWalk.php` / `Dsl/RuleWalker.php`; never a second field walk.
- **Links:** every client href goes through `lib/externalUrl.ts` (`isExternalUrl`).
- **Deprecating a PHP method:** removal timing in `VERSIONING.md`.
- **PHP size:** file ≤200 lines, function ≤50, ≤2 nesting levels (oxlint enforces this for TS
  only). DSL builders are exempt for their fluent method lists, not for their logic.
- **Bug** → a failing regression test first, then the fix.
- **DSL tests** assert the serialized node a consumer relies on, not builder state.
- Most client files are `.tsx` even without JSX — glob `name.ts*`.

## Commands

- PHP (`packages/php`): `vendor/bin/pest [--filter X]`, `vendor/bin/phpstan analyse`, `vendor/bin/pint`.
- Client (`packages/client`): `bun test [path]`, `bun run typecheck` (no global `tsc`).
- Root: `bun run lint`, `bun run format:check`, `bun run check:english`.
- Run only the tests for what you changed.

**`apps/demo` is not in CI** — touch it and run its suites yourself. `composer dev` serves it;
pages are a blank shell without Vite or `npm run build`. Login `admin@admin.com` / `password`.
`.env` is deny-listed. `composer smoke` runs the browser suite (`npx playwright install
chromium` on a "Playwright outdated" error). Page → URL: `grep -H -A2 'function path'
app/Admin/Pages/*.php`.

## ADRs

`packages/<pkg>/adr/<domain>.md`, one file per domain: frontmatter, `## Decisions` bullets
(append), short `## Why`. 200-line cap. Edit superseded decisions in place with
`> Replaces previous decision (see git history)`.

## PRs

Merging needs the PHP, Client and Lint checks green; merge with `gh pr merge --squash`. The PR
title is the changelog line; a breaking change in 0.x waits for the next minor, carries `!`
and adds steps to `UPGRADE.md`. Releases: `RELEASING.md`.

Auto-review is `pr-agent-pilot[bot]`: its verdict is the `triage` check-run, findings are inline
comments. After a fix, poll the `triage` check-run for the new commit (old threads stay).
Validate each finding, fix or reply, then resolve the thread (GraphQL `resolveReviewThread`).
`Devin Review` passes without reviewing.

**Screenshots.** A PR that changes non-test `packages/client/src/**/*.{tsx,css}`, or a DSL
change that renders differently, carries before/after shots (a GIF for a flow). From
`apps/demo`, with the demo served:

```bash
bunx playwright install chromium                          # once
bun tools/screenshots/capture.mjs posts-after /admin/posts   # full-page PNG at 2x
bun tools/screenshots/capture.mjs edit-flow /admin/posts --steps steps.mjs  # GIF
bun tools/screenshots/publish.mjs                         # commits, prints the PR markdown
```

`--steps` is a module whose default export is `async (page, frame) => {}`; each `await frame()`
adds a GIF frame. Flags: `--base`, `--theme light|dark`, `--as`, `--width`, `--height`. For the
"before" shot, stash the change while the server runs (PHP is reread per request; a client
change needs `npm run build` on each side). `publish.mjs` adds the shots in one commit and
deletes them in the next — paste its output into the PR body and don't rebase past those two
commits.
