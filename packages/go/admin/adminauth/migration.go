package adminauth

import (
	"context"

	"go.laravel.com/db"
	"go.laravel.com/schema"
)

// TwoFactorMigration adds the second factor's columns to the users table:
// Fortify's two_factor_secret, two_factor_recovery_codes and
// two_factor_confirmed_at, plus two_factor_last_used_step against replay.
// It adds only the missing ones, so a table PHP's --2fa migration already
// changed keeps its enrolled users. List it after the users table's migration.
var TwoFactorMigration = db.Migration{Name: "2026_01_01_000010_add_two_factor_columns_to_users_table", Run: addTwoFactorColumns}

func addTwoFactorColumns(ctx context.Context) error {
	columns := []struct {
		name string
		add  func(table *schema.Blueprint)
	}{
		{colSecret, func(t *schema.Blueprint) { t.Text(colSecret).Nullable() }},
		{colCodes, func(t *schema.Blueprint) { t.Text(colCodes).Nullable() }},
		{colConfirmed, func(t *schema.Blueprint) { t.Timestamp(colConfirmed).Nullable() }},
		{colLastStep, func(t *schema.Blueprint) { t.BigInteger(colLastStep).Nullable() }},
	}
	for _, column := range columns {
		has, err := schema.HasColumn(ctx, "users", column.name)
		if err != nil {
			return err
		}
		if has {
			continue
		}
		if err := schema.Alter(ctx, "users", column.add); err != nil {
			return err
		}
	}

	return nil
}
