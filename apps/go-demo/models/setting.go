package models

import (
	"time"

	"go.laravel.com/db"
)

type Theme struct {
	Primary string `json:"primary"`
	Accent  string `json:"accent"`
}

type Setting struct {
	ID              int64          `json:"id"`
	SiteName        string         `json:"site_name" db:",default"`
	Tagline         *string        `json:"tagline"`
	MaintenanceMode bool           `json:"maintenance_mode" db:",default"`
	MaxUploadMB     int64          `json:"max_upload_mb" db:"max_upload_mb,default"`
	LaunchDate      *time.Time     `json:"launch_date"`
	Theme           db.JSON[Theme] `json:"theme" db:",default"`
	CreatedAt       time.Time      `json:"created_at"`
	UpdatedAt       time.Time      `json:"updated_at"`
}
