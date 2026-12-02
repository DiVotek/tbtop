package models

import (
	"context"
	"time"

	"go.laravel.com/auth"
)

type User struct {
	ID              int64      `json:"id"`
	Name            string     `json:"name"`
	Email           string     `json:"email"`
	EmailVerifiedAt *time.Time `json:"email_verified_at"`
	Password        string     `json:"-"`
	RememberToken   *string    `json:"-"`
	Role            string     `json:"role" db:",default"`
	CityID          *int64     `json:"city_id"`
	CreatedAt       time.Time  `json:"created_at"`
	UpdatedAt       time.Time  `json:"updated_at"`

	City  *City  `json:"city,omitzero" model:"belongs_to"`
	Posts []Post `json:"posts,omitzero" model:"has_many,foreign_key=author_id"`
}

func CurrentUser(ctx context.Context) *User {
	return auth.User[User](ctx)
}
