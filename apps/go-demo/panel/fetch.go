package panel

import "github.com/DiVotek/tbtop/packages/go/admin"

// FetchRemote downloads the {url} an agent sends for an upload field over MCP.
// Tests swap it for a canned answer.
var FetchRemote = admin.PublicOnlyFetch
