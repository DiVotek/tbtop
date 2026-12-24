package admin

import (
	"bufio"
	"bytes"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"

	"go.laravel.com/console"
)

// The block skills:install keeps in the app's AGENTS.md: one line per
// installed package skill, so an agent sees the skills before it decides
// whether to load one. Text outside the markers is the app's own.
const (
	agentsBlockMark  = "<!-- BEGIN skills:install"
	agentsBlockStart = agentsBlockMark + ": written from the installed Go packages; rerun skills:install after an upgrade -->"
	agentsBlockEnd   = "<!-- END skills:install -->"
)

// syncAgentsFile writes or checks the skills block of the agents file. With
// check it writes nothing and reports whether the block is out of date.
func (c *skillsInstallCommand) syncAgentsFile(out *console.Console, sources []skillSource) (stale bool, err error) {
	if c.agents == "" {
		return false, nil
	}
	block, err := agentsBlock(c.agents, c.dir, sources)
	if err != nil {
		return false, err
	}
	current, err := os.ReadFile(c.agents)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return false, err
	}
	next, err := withAgentsBlock(string(current), block)
	if err != nil {
		return false, fmt.Errorf("%s: %w", c.agents, err)
	}
	if next == string(current) {
		out.Verbosef("%s is up to date.", c.agents)

		return false, nil
	}
	if c.check {
		return true, nil
	}
	if err := os.WriteFile(c.agents, []byte(next), 0o644); err != nil {
		return false, err
	}
	out.Stepf("Updated the skills list in %s", c.agents)

	return false, nil
}

// agentsBlock lists each skill by its folder, linked relative to the agents
// file, with the description from its SKILL.md front matter.
func agentsBlock(agentsFile, dir string, sources []skillSource) (string, error) {
	var b strings.Builder
	b.WriteString(agentsBlockStart + "\n")
	b.WriteString("## Skills from Go packages\n\n")
	b.WriteString("Read the matching skill before you change what it covers: each one matches the package version this app builds with.\n\n")
	for _, s := range sources {
		body, err := fs.ReadFile(s.from, "SKILL.md")
		if err != nil {
			return "", err
		}
		link, err := relativeTo(agentsFile, filepath.Join(dir, s.name, "SKILL.md"))
		if err != nil {
			return "", err
		}
		line := fmt.Sprintf("- [%s](%s)", s.name, filepath.ToSlash(link))
		if d := skillDescription(body); d != "" {
			line += ": " + d
		}
		b.WriteString(line + "\n")
	}
	b.WriteString(agentsBlockEnd + "\n")

	return b.String(), nil
}

// relativeTo is target's path from the folder of file, both resolved against
// the working directory first.
func relativeTo(file, target string) (string, error) {
	from, err := filepath.Abs(filepath.Dir(file))
	if err != nil {
		return "", err
	}
	to, err := filepath.Abs(target)
	if err != nil {
		return "", err
	}

	return filepath.Rel(from, to)
}

// skillDescription is the description line of a SKILL.md front matter.
func skillDescription(body []byte) string {
	sc := bufio.NewScanner(bytes.NewReader(body))
	if !sc.Scan() || strings.TrimSpace(sc.Text()) != "---" {
		return ""
	}
	for sc.Scan() {
		line := sc.Text()
		if strings.TrimSpace(line) == "---" {
			return ""
		}
		if v, ok := strings.CutPrefix(line, "description:"); ok {
			return strings.Trim(strings.TrimSpace(v), `"'`)
		}
	}

	return ""
}

// withAgentsBlock replaces the marked block in content, or appends it after a
// blank line when content has none; the app's own text stays byte for byte.
func withAgentsBlock(content, block string) (string, error) {
	start := strings.Index(content, agentsBlockMark)
	if start < 0 {
		if content == "" {
			return block, nil
		}

		if !strings.HasSuffix(content, "\n") {
			content += "\n"
		}

		return content + "\n" + block, nil
	}
	end := strings.Index(content[start:], agentsBlockEnd)
	if end < 0 {
		return "", errors.New("the skills:install block has no end marker; restore it or remove the start marker")
	}
	end += start + len(agentsBlockEnd)
	if end < len(content) && content[end] == '\n' {
		end++
	}

	return content[:start] + block + content[end:], nil
}
