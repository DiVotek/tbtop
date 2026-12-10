package models

import (
	"time"

	"go.laravel.com/db"
)

type Translations = map[string]string

type Section struct {
	Heading string `json:"heading"`
	Body    string `json:"body"`
}

type Post struct {
	ID           int64                    `json:"id"`
	Title        db.JSON[Translations]    `json:"title"`
	Intro        *db.JSON[Translations]   `json:"intro"`
	Slug         string                   `json:"slug"`
	Body         *db.JSON[map[string]any] `json:"body"`
	Published    bool                     `json:"published" db:",default"`
	PublishedAt  *time.Time               `json:"published_at"`
	Views        int64                    `json:"views" db:",default"`
	Rating       *float64                 `json:"rating"`
	Metadata     db.JSON[map[string]any]  `json:"metadata" db:",default"`
	AuthorID     *int64                   `json:"author_id"`
	Sections     *db.JSON[[]Section]      `json:"sections"`
	CoverURL     *string                  `json:"cover_url"`
	CoverMediaID *int64                   `json:"cover_media_id"`
	Color        *string                  `json:"color"`
	SortOrder    int64                    `json:"sort_order" db:",default"`
	DeletedAt    *time.Time               `json:"deleted_at"`
	CreatedAt    time.Time                `json:"created_at"`
	UpdatedAt    time.Time                `json:"updated_at"`

	Author *User `json:"author,omitzero" model:"belongs_to,foreign_key=author_id"`
}
