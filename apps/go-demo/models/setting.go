package models

import (
	"context"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/model"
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

// CurrentSetting returns the single settings row, creating it with the column
// defaults on first use. model.FirstOrCreate needs a lookup attribute since
// go.laravel.com v0.4.0, and this table has none: it holds one row.
func CurrentSetting(ctx context.Context) (Setting, error) {
	setting, err := model.Query[Setting]().OrderBy("id").First(ctx)
	if !db.IsNotFound(err) {
		return setting, err
	}
	setting = Setting{}
	return setting, model.Create(ctx, &setting)
}
