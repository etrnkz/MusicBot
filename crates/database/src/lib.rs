pub mod extended;
pub mod history;
pub mod models;
pub mod preferences;
pub mod users;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tracing::info;

#[derive(Debug, Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, sqlx::Error> {
        info!("Connecting to PostgreSQL database...");
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(database_url)
            .await?;
        info!("Database connection established");
        Ok(Self { pool })
    }

    pub async fn connect_with_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn run_migrations(&self) -> Result<(), sqlx::Error> {
        info!("Running database migrations...");
        sqlx::migrate!("../../migrations")
            .run(&self.pool)
            .await?;
        info!("Database migrations completed");
        Ok(())
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub fn users(&self) -> users::UserRepository {
        users::UserRepository::new(self.pool.clone())
    }

    pub fn history(&self) -> history::HistoryRepository {
        history::HistoryRepository::new(self.pool.clone())
    }

    pub fn preferences(&self) -> preferences::PreferencesRepository {
        preferences::PreferencesRepository::new(self.pool.clone())
    }

    pub fn extended(&self) -> extended::ExtendedRepository {
        extended::ExtendedRepository::new(self.pool.clone())
    }

    pub async fn health_check(&self) -> Result<(), sqlx::Error> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
