# Agent skills

`skills/<name>/` holds agent skills for apps that use these packages, versioned with the module.
Copy one into an app's `.agents/skills/` (Laravel for Go's skill folder):

```sh
cp -r "$(go list -m -f '{{.Dir}}' github.com/DiVotek/tbtop/packages/go)/skills/tbtop-admin-go" .agents/skills/
chmod -R u+w .agents/skills/tbtop-admin-go   # the module cache is read-only
```
