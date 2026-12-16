// Package skills embeds the agent skills that ship with the admin module.
// The admin's skills:install command writes them into an app's
// .agents/skills/; an app has no reason to import this package itself.
package skills

import "embed"

// FS holds one folder per skill (tbtop-admin-go/SKILL.md and its files).
//
//go:embed all:tbtop-admin-go
var FS embed.FS
