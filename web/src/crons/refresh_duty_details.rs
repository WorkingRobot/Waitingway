use super::CronJob;
use crate::{await_cancellable, stopwatch::Stopwatch, storage::db};
use serenity::async_trait;
use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct RefreshDutyDetails {
    pool: PgPool,
}

impl RefreshDutyDetails {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CronJob for RefreshDutyDetails {
    const NAME: &'static str = "refresh_duty_details";
    const PERIOD: Duration = Duration::from_secs(60 * 60);
    const TIMEOUT: Duration = Duration::from_secs(5 * 60);

    async fn run(&self, stop_signal: CancellationToken) -> anyhow::Result<()> {
        let pool = &self.pool;
        {
            let _s = Stopwatch::new("duty_details");
            await_cancellable!(db::stats::refresh_duty_details(pool), stop_signal);
        }
        {
            let _s = Stopwatch::new("duty_joins");
            await_cancellable!(db::stats::refresh_duty_joins(pool), stop_signal);
        }
        Ok(())
    }
}
