// Command tbtop sets the admin panel up in a Laravel for Go app. Run it from
// the app's root:
//
//	go get github.com/DiVotek/tbtop/packages/go@latest
//	go run github.com/DiVotek/tbtop/packages/go/cmd/tbtop install
//
// install writes the panel (panel/panel.go, panel/dashboard.go) and an
// admin:user command, lists the panel in bootstrap/app.go, and wires sign-in
// (the adminauth pages) and the migrations the chosen features need. It only
// adds: an existing file is left as it is unless --force, and a list that
// already holds an entry is not changed. Once the panel is installed, the
// app's own `go run . make:tbtop-resource Post` writes pages for a model.
package main

import (
	"fmt"
	"io"
	"os"
)

func main() {
	if err := run(os.Args[1:], ".", os.Stdout); err != nil {
		fmt.Fprintln(os.Stderr, "tbtop:", err)
		os.Exit(1)
	}
}

const usage = `Usage: tbtop install [flags]

Sets the admin panel up in the Laravel for Go app in the working directory.

Flags:
  --no-auth   Leave sign-in out: the app signs users in itself (LoginPath /login)
  --2fa       Add two-factor sign-in and its users-table migration
  --media     Add the media library and its migration
  --prefix    The panel's URL prefix (default /admin)
  --force     Overwrite panel files that already exist
`

func run(args []string, dir string, out io.Writer) error {
	if len(args) == 0 || args[0] == "-h" || args[0] == "--help" || args[0] == "help" {
		fmt.Fprint(out, usage)

		return nil
	}
	if args[0] != "install" {
		return fmt.Errorf("unknown command %q\n\n%s", args[0], usage)
	}
	opts, err := parseInstall(args[1:])
	if err != nil {
		return err
	}
	report, err := install(dir, opts)
	if err != nil {
		return err
	}
	report.print(out)

	return nil
}
