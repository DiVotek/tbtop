---
domain: forms
---

# Form client — autosave

## Decisions

- **Autosave runs a page action, not a new endpoint.** The form's `autosave` option names a
  server action (`needs: ['form']`) and the client posts it to `actions/{name}` like a click
  would. The server side is one builder method per stack; no new route, effect or handler kind.
- **The answer writes back only keys no field renders.** Of the effects, only `setFormData`
  on such keys (a lock version in the record) is applied, and the baseline moves to what was
  posted; every other effect is ignored. A rendered field is never touched by an autosave.
- **Retry the network, stop on a refusal.** No status, 408/425/429/502/503/504 back off
  (5 s doubling to 60 s); any other status or a `haltModal` stops autosave with one toast until
  the form is clean again.
- **A manual save goes after autosave.** Submit and form actions `settleAutosave()` (wait for the
  running request, take what it wrote back), and autosave holds until they `releaseAutosave()`.

## Why

The request came from CMS page drafts: closing the tab before "Save draft" lost the text, and the
draft action already existed with optimistic locking. Reusing that action keeps the server
contract unchanged, and restricting the write-back to unrendered values is the one rule that makes
a background answer safe against concurrent typing.
