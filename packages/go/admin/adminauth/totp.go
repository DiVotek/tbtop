package adminauth

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha1"
	"encoding/base32"
	"encoding/base64"
	"encoding/binary"
	"fmt"
	"math/big"
	"net/url"
	"strings"

	"rsc.io/qr"
)

// TOTP as authenticator apps (and PHP's google2fa) read it: RFC 6238 with
// HMAC-SHA1, 30-second steps and 6 digits.
const (
	totpPeriod = 30
	totpDigits = 6
	// secretBytes is a 32-character base32 secret, 160 bits as RFC 4226 advises.
	secretBytes = 20
)

var base32NoPad = base32.StdEncoding.WithPadding(base32.NoPadding)

// totp is the code of the base32 secret at step; "" for a secret that does
// not decode.
func totp(secret string, step int64) string {
	key, err := base32NoPad.DecodeString(strings.ToUpper(strings.TrimRight(secret, "=")))
	if err != nil {
		return ""
	}
	var counter [8]byte
	binary.BigEndian.PutUint64(counter[:], uint64(step))
	mac := hmac.New(sha1.New, key)
	mac.Write(counter[:])
	sum := mac.Sum(nil)
	offset := sum[len(sum)-1] & 0x0f
	value := binary.BigEndian.Uint32(sum[offset:offset+4]) & 0x7fffffff

	return fmt.Sprintf("%0*d", totpDigits, value%1_000_000)
}

func newSecret() string {
	b := make([]byte, secretBytes)
	_, _ = rand.Read(b)

	return base32NoPad.EncodeToString(b)
}

const alphanumeric = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789"

// randomString is n characters of [A-Za-z0-9], as Laravel's Str::random.
func randomString(n int) string {
	out := make([]byte, n)
	limit := big.NewInt(int64(len(alphanumeric)))
	for i := range out {
		k, _ := rand.Int(rand.Reader, limit)
		out[i] = alphanumeric[k.Int64()]
	}

	return string(out)
}

// otpauthURL is what the QR code holds: the account under issuer.
func otpauthURL(issuer, account, secret string) string {
	label := url.PathEscape(issuer) + ":" + url.PathEscape(account)
	query := url.Values{"secret": {secret}, "issuer": {issuer}, "algorithm": {"SHA1"}, "digits": {"6"}, "period": {"30"}}

	return "otpauth://totp/" + label + "?" + query.Encode()
}

// qrCode is the QR code of text as an SVG data URI, 192 px with a one-module
// quiet zone, so the profile shows it in a plain displayImage.
func qrCode(text string) (string, error) {
	code, err := qr.Encode(text, qr.M)
	if err != nil {
		return "", err
	}
	size := code.Size + 2
	var path strings.Builder
	for y := range code.Size {
		for x := range code.Size {
			if code.Black(x, y) {
				fmt.Fprintf(&path, "M%d %dh1v1h-1z", x+1, y+1)
			}
		}
	}
	svg := fmt.Sprintf(`<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 %d %d" shape-rendering="crispEdges"><rect width="100%%" height="100%%" fill="#fff"/><path fill="#000" d="%s"/></svg>`, size, size, path.String())

	return "data:image/svg+xml;base64," + base64.StdEncoding.EncodeToString([]byte(svg)), nil
}

// chunked is the secret in groups of four, as the profile shows the setup key.
func chunked(secret string) string {
	var groups []string
	for len(secret) > 4 {
		groups = append(groups, secret[:4])
		secret = secret[4:]
	}

	return strings.Join(append(groups, secret), " ")
}
