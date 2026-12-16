#!/usr/bin/env sh
# Prints the directory of the installed tbtop admin Go module (its source and doc comments).
set -eu

go list -m -f '{{.Dir}}' github.com/DiVotek/tbtop/packages/go
