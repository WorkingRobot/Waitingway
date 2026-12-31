use super::CronJob;
use crate::{
    await_cancellable,
    models::world_status::{WorldStatusResponse, WorldStatusWorldInfo},
    storage::{
        db,
        game::regional_status::{
            MAINTENANCE, ONLINE, PREFERRED, PREFERRED_PLUS, STANDARD, get_china_status,
            get_taiwan_status,
        },
    },
};
use reqwest::Client;
use serenity::async_trait;
use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct RefreshWorldStatuses {
    client: Client,
    pool: PgPool,
}

impl RefreshWorldStatuses {
    pub fn new(client: Client, pool: PgPool) -> Self {
        Self { client, pool }
    }

    async fn get_global(&self) -> anyhow::Result<Vec<WorldStatusWorldInfo>> {
        let resp = self
            .client
            .get("https://frontier.ffxiv.com/v2/world/status.json")
            .send()
            .await?
            .json::<WorldStatusResponse>()
            .await?;
        Ok(resp
            .data
            .into_iter()
            .flat_map(|region| region.dc)
            .flat_map(|dc| dc.world)
            .collect())
    }

    async fn get_china(&self) -> anyhow::Result<Vec<WorldStatusWorldInfo>> {
        Ok(get_china_status(&self.client)
            .await?
            .data
            .into_iter()
            .flat_map(|area| area.group)
            .map(|world| WorldStatusWorldInfo {
                name: world.name,
                status: if world.runing { ONLINE } else { MAINTENANCE },
                category: if world.isnew {
                    PREFERRED_PLUS
                } else if world.isupgrade {
                    PREFERRED
                } else {
                    STANDARD
                },
                create: world.iscreate,
            })
            .collect())
    }
}

#[async_trait]
impl CronJob for RefreshWorldStatuses {
    const NAME: &'static str = "refresh_world_statuses";
    const PERIOD: Duration = Duration::from_secs(60);

    async fn run(&self, stop_signal: CancellationToken) -> anyhow::Result<()> {
        let (global, china, taiwan) = await_cancellable!(
            async {
                anyhow::Ok(tokio::join!(
                    self.get_global(),
                    self.get_china(),
                    get_taiwan_status(&self.client)
                ))
            },
            stop_signal
        );

        let mut worlds = vec![];
        for (region, result) in [("Global", global), ("China", china), ("Taiwan", taiwan)] {
            match result {
                Ok(statuses) => worlds.extend(statuses),
                Err(e) => log::error!("Failed to fetch {region} world statuses: {e:?}"),
            }
        }

        let result = db::world_status::add_world_statuses(&self.pool, worlds).await;
        if let Err(e) = result {
            log::error!("Failed to refresh world statuses: {:?}", e);
        }

        Ok(())
    }
}
