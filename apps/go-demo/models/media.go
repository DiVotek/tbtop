package models

import "time"

// Media is a row of the demo's own uploads table (the Media pages); the media
// library keeps its files in the package's tbtop_media table.
type Media struct {
	ID        int64     `json:"id"`
	Path      string    `json:"path"`
	Filename  string    `json:"filename"`
	URL       string    `json:"url"`
	MimeType  string    `json:"mime_type"`
	Filesize  int64     `json:"filesize"`
	Width     *int64    `json:"width"`
	Height    *int64    `json:"height"`
	Alt       *string   `json:"alt"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

func (Media) TableName() string { return "media" }
