package models

import (
	"time"

	"go.laravel.com/db"
)

type Brand struct {
	ID        int64                 `json:"id"`
	Name      db.JSON[Translations] `json:"name"`
	Slug      string                `json:"slug"`
	Website   *string               `json:"website"`
	CreatedAt time.Time             `json:"created_at"`
	UpdatedAt time.Time             `json:"updated_at"`
}
