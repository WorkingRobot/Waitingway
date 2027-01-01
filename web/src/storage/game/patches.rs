use super::{GameDataError, impl_game_data};
use crate::models::stats::Patch;
use reqwest::Client;
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::BTreeMap;

const URL: &str =
    "https://raw.githubusercontent.com/WorkingRobot/ffxiv-patches/refs/heads/main/metadata/global.json";

#[derive(Debug, Deserialize)]
struct Metadata {
    pub patches: BTreeMap<String, MetadataPatch>,
}

#[derive(Debug, Deserialize)]
struct MetadataPatch {
    pub version: String,
    pub released: Option<String>,
}

pub struct PatchData {
    pub patches: Vec<Patch>,
}

impl PatchData {
    pub async fn new(_pool: &PgPool, client: &Client) -> Result<Self, GameDataError> {
        let metadata: Metadata = client
            .get(URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Self {
            patches: metadata
                .patches
                .into_values()
                .filter_map(|p| {
                    Some(Patch {
                        name: p.version,
                        date: p.released?,
                    })
                })
                .collect(),
        })
    }
}

impl_game_data!(refreshable PatchData, PATCH_DATA);
