package adminauth

import (
	"encoding/base64"
	"strings"
	"testing"
)

// RFC 6238 appendix B, SHA1, cut to six digits.
func TestTOTPMatchesTheRFCVectors(t *testing.T) {
	secret := base32NoPad.EncodeToString([]byte("12345678901234567890"))
	for unix, want := range map[int64]string{59: "287082", 1111111109: "081804", 1234567890: "005924", 2000000000: "279037"} {
		if got := totp(secret, unix/totpPeriod); got != want {
			t.Errorf("totp at %d = %s, want %s", unix, got, want)
		}
	}
	if got := totp("not base32!", 1); got != "" {
		t.Errorf("a bad secret gave %q", got)
	}
}

func TestNewSecretIsThirtyTwoBase32Characters(t *testing.T) {
	secret := newSecret()
	if len(secret) != 32 || totp(secret, 1) == "" {
		t.Fatalf("secret %q", secret)
	}
	if newSecret() == secret {
		t.Fatal("two secrets match")
	}
}

func TestRecoveryCodesHaveFortifysShape(t *testing.T) {
	code := randomString(10) + "-" + randomString(10)
	if len(code) != 21 || strings.Trim(code, alphanumeric+"-") != "" {
		t.Fatalf("code %q", code)
	}
}

func TestQRCodeIsAnSVGDataURI(t *testing.T) {
	uri, err := qrCode(otpauthURL("Tabletop Go", "admin@admin.com", newSecret()))
	if err != nil {
		t.Fatal(err)
	}
	encoded, ok := strings.CutPrefix(uri, "data:image/svg+xml;base64,")
	if !ok {
		t.Fatalf("uri %.40s", uri)
	}
	svg, err := base64.StdEncoding.DecodeString(encoded)
	if err != nil || !strings.HasPrefix(string(svg), "<svg") || !strings.Contains(string(svg), "M1 1h1v1h-1z") {
		t.Fatalf("svg %.120s (%v)", svg, err)
	}
}

func TestOtpauthURLNamesIssuerAndAccount(t *testing.T) {
	got := otpauthURL("Tabletop Go", "a@b.c", "ABC")
	want := "otpauth://totp/Tabletop%20Go:a@b.c?algorithm=SHA1&digits=6&issuer=Tabletop+Go&period=30&secret=ABC"
	if got != want {
		t.Fatalf("got  %s\nwant %s", got, want)
	}
}

func TestHelpers(t *testing.T) {
	if got := chunked("ABCDEFGHIJ"); got != "ABCD EFGH IJ" {
		t.Errorf("chunked = %q", got)
	}
	if got := choice("one left|:count left", 1); got != "one left" {
		t.Errorf("choice(1) = %q", got)
	}
	if got := choice("one left|many left", 3); got != "many left" {
		t.Errorf("choice(3) = %q", got)
	}
	if !sixDigits("012345") || sixDigits("12345") || sixDigits("12345a") {
		t.Error("sixDigits")
	}
	if !under("profile/forms/password", "profile") || under("profile-settings", "profile") || !under("profile", "profile") {
		t.Error("under")
	}
}
