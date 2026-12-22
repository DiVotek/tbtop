package models

import (
	"context"
	"strconv"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/mail"
)

type User struct {
	ID              int64      `json:"id"`
	Name            string     `json:"name"`
	Email           string     `json:"email"`
	EmailVerifiedAt *time.Time `json:"email_verified_at"`
	Password        string     `json:"-"`
	RememberToken   *string    `json:"-"`
	Role            Role       `json:"role" db:",default"`
	CityID          *int64     `json:"city_id"`
	CreatedAt       time.Time  `json:"created_at"`
	UpdatedAt       time.Time  `json:"updated_at"`

	City  *City  `json:"city,omitzero" model:"belongs_to"`
	Posts []Post `json:"posts,omitzero" model:"has_many,foreign_key=author_id"`
}

// AuthIdentifier is the user's id as sessions and remember cookies store it.
func (u User) AuthIdentifier() string { return strconv.FormatInt(u.ID, 10) }

// AuthPassword is the user's password hash.
func (u User) AuthPassword() string { return u.Password }

// AuthRememberToken is the user's remember token, "" when there is none.
func (u User) AuthRememberToken() string {
	if u.RememberToken == nil {
		return ""
	}
	return *u.RememberToken
}

// HasVerifiedEmail reports a confirmed address: until then the panel sends
// the user to its verify-email page.
func (u User) HasVerifiedEmail() bool { return u.EmailVerifiedAt != nil }

// EmailForVerification is the address the verification link confirms.
func (u User) EmailForVerification() string { return u.Email }

// MailAddress is where the reset and verification mails go.
func (u User) MailAddress() mail.Address { return mail.Address{Name: u.Name, Email: u.Email} }

func CurrentUser(ctx context.Context) *User {
	return auth.User[User](ctx)
}

// Role is what a user may do in the panel.
type Role string

const (
	RoleAdmin Role = "admin"
	RoleUser  Role = "user"
)

// Cases lists every role.
func (Role) Cases() []Role { return []Role{RoleAdmin, RoleUser} }

// Label is the role as the panel shows it.
func (r Role) Label() string { return map[Role]string{RoleAdmin: "Admin", RoleUser: "User"}[r] }

// Color is the role's badge color.
func (r Role) Color() string { return map[Role]string{RoleAdmin: "primary", RoleUser: "gray"}[r] }
