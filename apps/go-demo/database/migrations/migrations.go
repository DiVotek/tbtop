package migrations

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/adminauth"
	"go.laravel.com/db"
)

var All = []db.Migration{
	{Name: "0001_01_01_000000_create_users_table", Run: createUsersTable},
	{Name: "0001_01_01_000001_create_cache_table", Run: createCacheTable},
	{Name: "0001_01_01_000002_create_jobs_table", Run: createJobsTable},
	adminauth.TwoFactorMigration,
	{Name: "2026_12_02_000001_create_locations_tables", Run: createLocationsTables},
	{Name: "2026_12_02_000002_add_role_and_city_to_users_table", Run: addRoleAndCityToUsersTable},
	{Name: "2026_12_02_000003_create_posts_table", Run: createPostsTable},
	{Name: "2026_12_02_000004_create_brands_and_settings_tables", Run: createBrandsAndSettingsTables},
	{Name: "2026_12_02_000005_create_notifications_table", Run: createNotificationsTable},
	{Name: "2026_12_02_000006_create_personal_access_tokens_table", Run: createPersonalAccessTokensTable},
	admin.MediaMigration,
	admin.MediaKeyMigration,
	{Name: "2026_12_03_000001_create_media_table", Run: createMediaTable},
	{Name: "2026_12_03_000002_add_cover_media_id_to_posts_table", Run: addCoverMediaIDToPostsTable},
}
