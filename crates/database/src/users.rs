use sqlx::PgPool;
use tracing::instrument;

use crate::models::UserRow;

pub struct UserRepository {
    pool: PgPool,
}

impl UserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[instrument(skip(self))]
    pub async fn get_or_create(&self, id: i64, username: Option<&str>, first_name: &str, last_name: Option<&str>, language_code: Option<&str>) -> Result<UserRow, sqlx::Error> {
        sqlx::query_as::<_, UserRow>(
            r#"
            INSERT INTO users (id, username, first_name, last_name, language_code)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (id) DO UPDATE SET
                username = EXCLUDED.username,
                first_name = EXCLUDED.first_name,
                last_name = EXCLUDED.last_name,
                language_code = EXCLUDED.language_code,
                updated_at = NOW()
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(username)
        .bind(first_name)
        .bind(last_name)
        .bind(language_code)
        .fetch_one(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_by_id(&self, id: i64) -> Result<Option<UserRow>, sqlx::Error> {
        sqlx::query_as::<_, UserRow>(
            "SELECT * FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn is_banned(&self, id: i64) -> Result<bool, sqlx::Error> {
        let result = sqlx::query_scalar::<_, bool>(
            "SELECT is_banned FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(result.unwrap_or(false))
    }

    #[instrument(skip(self))]
    pub async fn increment_recognitions(&self, id: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE users SET total_recognitions = total_recognitions + 1, updated_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[instrument(skip(self))]
    pub async fn increment_downloads(&self, id: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE users SET total_downloads = total_downloads + 1, updated_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[instrument(skip(self))]
    pub async fn set_banned(&self, id: i64, banned: bool) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE users SET is_banned = $1, updated_at = NOW() WHERE id = $2",
        )
        .bind(banned)
        .bind(id)
        .execute(&self.pool)
        .await
        .map(|_| ())
    }

    #[instrument(skip(self))]
    pub async fn get_top_users(&self, limit: i64) -> Result<Vec<UserRow>, sqlx::Error> {
        sqlx::query_as::<_, UserRow>(
            "SELECT * FROM users ORDER BY total_recognitions DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_total_users(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await
    }
}
