package models

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"log/slog"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"
)

// IssueToken stores a new personal access token for the user and returns its
// plain text once; only its SHA-256 is kept.
func IssueToken(ctx context.Context, userID int64, name string) (string, error) {
	raw := make([]byte, 32)
	if _, err := rand.Read(raw); err != nil {
		return "", err
	}
	plain := hex.EncodeToString(raw)
	now := date.Now(ctx)
	err := db.Table("personal_access_tokens").Insert(ctx, db.Values{
		"user_id": userID, "name": name, "token": hashToken(plain), "created_at": now, "updated_at": now,
	})

	return plain, err
}

// UserByToken is the owner of a plain token, or nil when it matches none.
func UserByToken(ctx context.Context, plain string) *User {
	if plain == "" {
		return nil
	}
	userID, err := db.Table("personal_access_tokens").WhereEq("token", hashToken(plain)).Value[int64](ctx, "user_id")
	if err != nil {
		return nil
	}
	user, err := model.Query[User]().WhereEq("id", userID).First(ctx)
	if err != nil {
		return nil
	}
	// A failed last_used_at write does not fail the sign-in, but is logged.
	if _, err := db.Table("personal_access_tokens").WhereEq("token", hashToken(plain)).Update(ctx, db.Values{"last_used_at": date.Now(ctx)}); err != nil {
		slog.ErrorContext(ctx, "token last_used_at update failed", "error", err)
	}

	return &user
}

func hashToken(plain string) string {
	sum := sha256.Sum256([]byte(plain))

	return hex.EncodeToString(sum[:])
}

// Token is a personal access token; only its hash is stored.
type Token struct {
	ID         int64      `json:"id"`
	UserID     int64      `json:"user_id"`
	Name       string     `json:"name"`
	Token      string     `json:"-"`
	LastUsedAt *time.Time `json:"last_used_at"`
	CreatedAt  time.Time  `json:"created_at"`
	UpdatedAt  time.Time  `json:"updated_at"`
}

// TableName is where tokens live.
func (Token) TableName() string { return "personal_access_tokens" }
