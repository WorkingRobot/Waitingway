use std::collections::HashMap;

use super::{
    api::{GameSheet, XivApiIcon, XivApiLink, search_xivapi},
    impl_game_data,
};
use crate::{
    models::stats::{QueueInfo, QueueType},
    stopwatch::Stopwatch,
    storage::db,
};
use reqwest::Client;
use serde::Deserialize;
use serenity::async_trait;
use sqlx::PgPool;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiContentType {
    pub icon: XivApiIcon,
    pub name: String,
}

impl From<XivApiContentType> for QueueType {
    fn from(value: XivApiContentType) -> Self {
        Self {
            name: value.name,
            icon: value.icon.id,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiContentRoulette {
    pub content_type: XivApiLink<XivApiContentType>,
    pub image: XivApiIcon,
    #[serde(rename = "IsPvP")]
    pub is_pvp: bool,
    pub name: String,
    pub required_level: u8,
    pub sort_key: u16,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiExVersion {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiTerritoryType {
    pub ex_version: XivApiLink<XivApiExVersion>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiContentUICategory {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiContentFinderCondition {
    pub class_job_level_required: u8,
    pub content_type: XivApiLink<XivApiContentType>,
    #[serde(rename = "ContentUICategory")]
    pub content_ui_category: XivApiLink<XivApiContentUICategory>,
    pub daily_frontline_challenge: bool,
    pub image: XivApiIcon,
    pub name: String,
    #[serde(rename = "PvP")]
    pub pvp: bool,
    pub sort_key: u16,
    pub territory_type: XivApiLink<XivApiTerritoryType>,
}

struct ContentRouletteSheet;
struct ContentFinderConditionSheet;

#[async_trait]
impl GameSheet for ContentRouletteSheet {
    type Element = ContentRouletteInfo;
    const USES_DATABASE: bool = false;

    async fn get_xivapi(client: &Client) -> Result<Vec<Self::Element>, reqwest::Error> {
        Ok(search_xivapi::<XivApiContentRoulette>(
            client,
            "ContentRoulette",
            "-Image=0",
            "Name,Image,IsPvP,RequiredLevel,SortKey,ContentType.Name,ContentType.Icon",
        )
        .await?
        .into_iter()
        .flatten()
        .map(|r| {
            let id = r.row_id as u8;
            let image_path = r.fields.image.path_hr1;
            ContentRouletteInfo {
                id,
                info: QueueInfo {
                    name: r.fields.name,
                    level: r.fields.required_level,
                    pvp: r.fields.is_pvp,
                    sort_key: (0, r.fields.sort_key),
                    content_type: r.fields.content_type.fields.into(),
                    image: r.fields.image.id,
                    expansion: None,
                },
                image_path,
            }
        })
        .collect())
    }
}

#[async_trait]
impl GameSheet for ContentFinderConditionSheet {
    type Element = ContentFinderInfo;
    const USES_DATABASE: bool = false;

    async fn get_xivapi(client: &Client) -> Result<Vec<Self::Element>, reqwest::Error> {
        Ok(search_xivapi::<XivApiContentFinderCondition>(
            client,
            "ContentFinderCondition",
            "-Image=0",
            "Name,Image,PvP,ClassJobLevelRequired,SortKey,ContentType.Name,ContentType.Icon,ContentUICategory.Name,DailyFrontlineChallenge,TerritoryType.ExVersion.Name",
        )
        .await?
        .into_iter()
        .flatten()
        .map(|r| {
            let id = r.row_id;
            let mut name = r.fields.name;
            // Capitalize first letter
            if let Some(c) = name.chars().next() {
                let ch = c.to_uppercase().to_string();
                name.replace_range(..c.len_utf8(), &ch);
            }
            let image_path = r.fields.image.path_hr1;
            ContentFinderInfo {
                id,
                expansion_id: r.fields.territory_type.fields.ex_version.row_id,
                duty_name: if r.fields.daily_frontline_challenge {
                    r.fields.content_ui_category.fields.name
                } else {
                    name.clone()
                },
                info: QueueInfo {
                    name,
                    level: r.fields.class_job_level_required,
                    pvp: r.fields.pvp,
                    sort_key: (
                        r.fields.territory_type.fields.ex_version.row_id,
                        r.fields.sort_key,
                    ),
                    content_type: r.fields.content_type.fields.into(),
                    image: r.fields.image.id,
                    expansion: Some(r.fields.territory_type.fields.ex_version.fields.name),
                },
                image_path,
            }
        })
        .collect())
    }
}

pub struct ContentRouletteInfo {
    pub id: u8,
    pub info: QueueInfo,
    pub image_path: String,
}

pub struct ContentFinderInfo {
    pub id: u16,
    pub expansion_id: u16,
    pub duty_name: String,
    pub info: QueueInfo,
    pub image_path: String,
}

impl ContentFinderInfo {
    pub fn duty_key(&self) -> (&str, &str) {
        (&self.duty_name, &self.info.content_type.name)
    }
}

pub struct ContentData {
    pub roulettes: HashMap<u8, ContentRouletteInfo>,
    pub content: HashMap<u16, ContentFinderInfo>,
}

impl ContentData {
    pub const DEFAULT_IMAGE: &'static str = "ui/icon/112000/112034_hr1.tex";

    pub async fn new(pool: &PgPool, client: &Client) -> Result<Self, super::GameDataError> {
        let _s = Stopwatch::new("Content Data Init");
        let content = ContentFinderConditionSheet::get_and_upsert(pool, client).await?;
        db::content::upsert_contents(pool, &content).await?;
        Ok(ContentData {
            roulettes: ContentRouletteSheet::get_and_upsert(pool, client)
                .await?
                .into_iter()
                .map(|r| (r.id, r))
                .collect(),
            content: content.into_iter().map(|r| (r.id, r)).collect(),
        })
    }

    pub fn get_expansion_name(&self, id: u16) -> Option<&str> {
        self.content
            .values()
            .find(|c| c.expansion_id == id)
            .and_then(|c| c.info.expansion.as_deref())
    }

    pub fn get_roulette_by_id(&self, id: u8) -> Option<&ContentRouletteInfo> {
        self.roulettes.get(&id)
    }

    pub fn get_content_by_id(&self, id: u16) -> Option<&ContentFinderInfo> {
        self.content.get(&id)
    }

    pub fn get_duty_name(&self, id: u16) -> String {
        self.get_content_by_id(id)
            .map_or_else(|| format!("Content {}", id), |r| r.duty_name.clone())
    }

    pub fn get_duty_content_ids(&self, duty: &ContentFinderInfo) -> Vec<u16> {
        let mut ids: Vec<_> = self
            .content
            .values()
            .filter(|c| c.duty_key() == duty.duty_key())
            .map(|c| c.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn get_roulette_name(&self, id: u8) -> String {
        self.get_roulette_by_id(id)
            .map_or_else(|| format!("Roulette {}", id), |r| r.info.name.clone())
    }

    pub fn get_content_name(&self, id: u16) -> String {
        self.get_content_by_id(id)
            .map_or_else(|| format!("Content {}", id), |r| r.info.name.clone())
    }

    pub fn get_roulette_image(&self, id: u8) -> String {
        self.get_roulette_by_id(id)
            .map_or_else(|| Self::DEFAULT_IMAGE.to_string(), |r| r.image_path.clone())
    }

    pub fn get_content_image(&self, id: u16) -> String {
        self.get_content_by_id(id)
            .map_or_else(|| Self::DEFAULT_IMAGE.to_string(), |r| r.image_path.clone())
    }
}

impl_game_data!(refreshable ContentData, CONTENT_DATA);
