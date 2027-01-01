use super::CronJob;
use crate::{
    await_cancellable,
    storage::game::{content, patches},
};
use reqwest::Client;
use serenity::async_trait;
use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct RefreshContent {
    pool: PgPool,
    client: Client,
}

impl RefreshContent {
    pub fn new(pool: PgPool, client: Client) -> Self {
        Self { pool, client }
    }
}

#[async_trait]
impl CronJob for RefreshContent {
    const NAME: &'static str = "refresh_content";
    const PERIOD: Duration = Duration::from_secs(60 * 60 * 24);

    async fn run(&self, stop_signal: CancellationToken) -> anyhow::Result<()> {
        await_cancellable!(content::refresh(&self.pool, &self.client), stop_signal);
        await_cancellable!(patches::refresh(&self.pool, &self.client), stop_signal);
        Ok(())
    }
}
