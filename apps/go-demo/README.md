# tbtop · go demo

A [Laravel for Go](https://laravel.com/go/docs) app that will host the Go port of
`tbtop/admin`, mirroring `apps/demo` (PHP) and `apps/node-demo`. It started from the
[`laravel/go`](https://github.com/laravel/go) skeleton, so `AGENTS.md` and
`.agents/skills/` are the framework's own agent guides; read them before changing code here.

Today it has the demo's data model (users, posts, brands, countries, cities, settings), its
seed data, and session login. The admin panel replaces the placeholder dashboard once
`packages/go` lands.

## Setup

Needs Go 1.27+ and Node 22+.

```bash
cp .env.example .env
go run . key:generate
go run . migrate:fresh --seed
npm install && npm run build
go run .                      # http://localhost:8020/admin
```

Sign in as `admin@admin.com` / `password`. SQLite lives at `storage/database.sqlite`.
`npm run dev` runs the server, queue worker and Vite together (`laravel dev` does the same
when the Laravel CLI is installed).

## Checks

```bash
go vet ./... && go test ./...
npm run types:check && npm run check
```
