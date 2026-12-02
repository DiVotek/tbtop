package mcp

import (
	"context"
	"errors"
	"net"
	"net/http"
	"net/netip"
	"syscall"
	"time"
)

// deniedPrefixes are non-public ranges the netip predicates do not cover.
var deniedPrefixes = []netip.Prefix{
	netip.MustParsePrefix("0.0.0.0/8"),
	netip.MustParsePrefix("100.64.0.0/10"),
	netip.MustParsePrefix("192.0.0.0/24"),
	netip.MustParsePrefix("198.18.0.0/15"),
	netip.MustParsePrefix("240.0.0.0/4"),
}

var nat64 = netip.MustParsePrefix("64:ff9b::/96")

// publicAddr is whether ip is a public unicast address; an IPv4 embedded in the
// NAT64 prefix is judged as that IPv4.
func publicAddr(ip netip.Addr) bool {
	ip = ip.Unmap()
	if nat64.Contains(ip) {
		raw := ip.As16()
		ip = netip.AddrFrom4([4]byte{raw[12], raw[13], raw[14], raw[15]})
	}
	if !ip.IsGlobalUnicast() || ip.IsPrivate() || ip.IsLoopback() || ip.IsLinkLocalUnicast() {
		return false
	}
	for _, prefix := range deniedPrefixes {
		if prefix.Contains(ip) {
			return false
		}
	}

	return true
}

var errNonPublic = errors.New("admin: refusing a non-public address")

var publicOnlyClient = &http.Client{
	Timeout: 30 * time.Second,
	Transport: &http.Transport{
		// No proxy: the dial-time check must see the real destination.
		Proxy: nil,
		DialContext: (&net.Dialer{
			Timeout: 10 * time.Second,
			// Checked at dial time, so redirects and DNS rebinding are covered too.
			Control: func(_, address string, _ syscall.RawConn) error {
				host, _, err := net.SplitHostPort(address)
				if err != nil {
					return err
				}
				ip, err := netip.ParseAddr(host)
				if err != nil || !publicAddr(ip) {
					return errNonPublic
				}

				return nil
			},
		}).DialContext,
	},
}

// PublicOnlyFetch is a FetchRemote that reaches only public addresses, for
// Config.FetchRemote: loopback, private, link-local, CGNAT and reserved ranges are refused.
func PublicOnlyFetch(ctx context.Context, url string) (*http.Response, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}

	return publicOnlyClient.Do(req)
}
