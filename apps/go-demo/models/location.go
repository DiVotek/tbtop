package models

import "time"

type Country struct {
	ID        int64     `json:"id"`
	Name      string    `json:"name"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`

	Cities []City `json:"cities,omitzero" model:"has_many"`
}

type City struct {
	ID        int64     `json:"id"`
	CountryID int64     `json:"country_id"`
	Name      string    `json:"name"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`

	Country *Country `json:"country,omitzero" model:"belongs_to"`
	Users   []User   `json:"users,omitzero" model:"has_many"`
}
