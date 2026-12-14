use sqlx::{
    PgPool,
    migrate::{Migrate, MigrateError},
};

const LEGACY_COLLECTIONS: i64 = 20260212000001;
const COLLECTIONS: i64 = 20260212000002;

/// Some early databases recorded the same collections SQL under two versions.
/// Recognize that pair only on databases where both versions already exist.
pub async fn run_migrations(pool: &PgPool, ignore_missing: bool) -> Result<(), MigrateError> {
    let mut conn = pool.acquire().await?;
    // Never return a session holding the advisory lock to the pool, even on cancellation.
    conn.close_on_drop();
    conn.lock().await?;
    conn.ensure_migrations_table().await?;

    let mut migrator = sqlx::migrate!("./migrations");
    let applied = conn.list_applied_migrations().await?;
    if applied.iter().any(|m| m.version == LEGACY_COLLECTIONS) {
        if !applied.iter().any(|m| m.version == COLLECTIONS) {
            return Err(MigrateError::VersionMissing(LEGACY_COLLECTIONS));
        }
        let mut alias = migrator
            .iter()
            .find(|m| m.version == COLLECTIONS)
            .cloned()
            .ok_or(MigrateError::VersionMissing(COLLECTIONS))?;
        alias.version = LEGACY_COLLECTIONS;
        // SQLx validates both checksums and rejects failed history before applying new SQL.
        migrator.migrations.to_mut().insert(0, alias);
    }

    if ignore_missing {
        tracing::warn!(
            "Migration recovery override enabled: applied versions absent from this binary will be ignored"
        );
    }
    migrator
        .set_ignore_missing(ignore_missing)
        .set_locking(false);
    migrator.run(&mut *conn).await?;
    conn.unlock().await
}
