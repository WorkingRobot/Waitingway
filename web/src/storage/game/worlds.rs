use super::{
    GameData,
    api::{GameSheet, XivApiLink, search_xivapi},
    impl_game_data,
    regional_status::{REGIONAL_TIMEOUT, get_china_status, get_taiwan_status},
};
use crate::{
    models::world_info::WorldInfo,
    stopwatch::Stopwatch,
    storage::db,
};
use anyhow::Context;
use fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};
use ironworks::{
    FileStream, Ironworks, Resource,
    excel::{Excel, Row},
};
use itertools::Itertools;
use poise::ChoiceParameter;
use reqwest::Client;
use serde::Deserialize;
use serenity::async_trait;
use sqlx::PgPool;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt::{self, Display, Formatter},
    io::Cursor,
};
use tokio::runtime::Handle;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiWorld {
    pub is_public: bool,
    pub name: String,
    pub logical_data_center: XivApiLink<XivApiDataCenter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XivApiDataCenter {
    pub is_cloud: bool,
    pub name: String,
    #[serde(rename = "Region@as(raw)")]
    pub region: u8,
}

fn region_names(region_id: u8) -> (&'static str, &'static str) {
    match region_id {
        1 => ("Japan", "JP"),
        2 => ("America", "NA"),
        3 => ("Europe", "EU"),
        4 => ("Oceania", "OC"),
        5 => ("China", "CN"),
        6 => ("Korea", "KR"),
        7 => ("Cloud", "CL"),
        8 => ("Taiwan", "TW"),
        _ => ("Unknown", "??"),
    }
}

pub const CHINA_REGION: u16 = 5;
const KOREA_WORLDS: [u16; 5] = [2075, 2076, 2077, 2078, 2080];

async fn get_china_datacenters(client: &Client) -> anyhow::Result<HashMap<String, (u16, String)>> {
    let (status, datacenters) = tokio::try_join!(
        get_china_status(client),
        search_xivapi::<XivApiDataCenter>(
            client,
            "WorldDCGroupType",
            "Region=5",
            "Name,Region@as(raw),IsCloud",
        ),
    )?;
    let ids = datacenters
        .into_iter()
        .flatten()
        .map(|dc| (dc.fields.name, dc.row_id))
        .collect::<HashMap<_, _>>();

    let mut ret = HashMap::new();
    for area in status.data {
        let id = *ids
            .get(&area.area_name)
            .with_context(|| format!("Unknown China datacenter {}", area.area_name))?;
        for world in area.group {
            ret.insert(world.name, (id, area.area_name.clone()));
        }
    }
    Ok(ret)
}

const TAIWAN_REGION: u8 = 8;

struct TaiwanResource {
    client: Client,
    runtime: Handle,
}

impl Resource for TaiwanResource {
    fn version(&self, _path: &str) -> Result<String, ironworks::Error> {
        Ok("latest".to_string())
    }

    fn file(&self, path: &str) -> Result<Box<dyn FileStream>, ironworks::Error> {
        let data = self
            .runtime
            .block_on(async {
                self.client
                    .get(format!(
                        "https://xiviewer.app/api/taiwan/latest/file/{}/",
                        path.to_lowercase()
                    ))
                    .timeout(REGIONAL_TIMEOUT)
                    .send()
                    .await?
                    .error_for_status()?
                    .bytes()
                    .await
            })
            .map_err(|e| ironworks::Error::Resource(e.into()))?;
        Ok(Box::new(Cursor::new(data)))
    }
}

fn read_taiwan_worlds(resource: TaiwanResource) -> anyhow::Result<Vec<WorldInfo>> {
    let excel = Excel::new(Ironworks::new().with_resource(Box::new(resource) as Box<dyn Resource>));
    let datacenters = excel.sheet("WorldDCGroupType")?;
    let (region_name, region_abbreviation) = region_names(TAIWAN_REGION);

    let mut ret = vec![];
    for world in excel.sheet("World")? {
        let datacenter_id = world.field(4)?.into_u8().ok().context("Invalid DataCenter")?;
        let Ok(datacenter) = datacenters.row(datacenter_id.into()) else {
            continue;
        };
        if datacenter.field(3)?.into_u8().ok() != Some(TAIWAN_REGION) {
            continue;
        }
        let name = |row: &Row, column: usize| -> anyhow::Result<String> {
            let name = row.field(column)?.into_string().ok().context("Invalid Name")?;
            Ok(name.to_string())
        };
        ret.push(WorldInfo {
            world_id: world.row_id().try_into()?,
            world_name: name(&world, 1)?,
            datacenter_id: datacenter_id.into(),
            datacenter_name: name(&datacenter, 0)?,
            region_id: TAIWAN_REGION.into(),
            region_name: region_name.to_string(),
            region_abbreviation: region_abbreviation.to_string(),
            is_cloud: false,
            hidden: false,
        });
    }
    Ok(ret)
}

async fn get_taiwan_worlds(client: &Client) -> anyhow::Result<Vec<WorldInfo>> {
    let resource = TaiwanResource {
        client: client.clone(),
        runtime: Handle::current(),
    };
    let (mut worlds, statuses) = tokio::try_join!(
        async { tokio::task::spawn_blocking(|| read_taiwan_worlds(resource)).await? },
        get_taiwan_status(client),
    )?;
    let open = statuses
        .into_iter()
        .map(|world| world.name)
        .collect::<HashSet<_>>();
    worlds.retain(|world| open.contains(&world.world_name));
    Ok(worlds)
}

struct WorldSheet;

#[async_trait]
impl GameSheet for WorldSheet {
    type Element = WorldInfo;
    const USES_DATABASE: bool = true;

    async fn get_xivapi(client: &Client) -> Result<Vec<Self::Element>, reqwest::Error> {
        let mut worlds = search_xivapi::<XivApiWorld>(
            client,
            "World",
            // UserType 9 is NA Cloud Test which is public for some reason
            // 101 is China, 201 is Korea
            "-UserType=9 +(IsPublic=1 UserType=101 UserType=201)",
            "Name,LogicalDataCenter.Region@as(raw),LogicalDataCenter.Name,LogicalDataCenter.IsCloud,IsPublic",
        )
        .await?
        .into_iter()
        .flatten()
        .map(|r| {
            let world_id = r.row_id;
            let world_name = r.fields.name;
            let datacenter_id = r.fields.logical_data_center.row_id;
            let datacenter_name = r.fields.logical_data_center.fields.name;
            let region_id = r.fields.logical_data_center.fields.region;
            let (region_name, region_abbreviation) = region_names(region_id);
            let is_cloud = r.fields.logical_data_center.fields.is_cloud;
            let hidden = !r.fields.is_public && !KOREA_WORLDS.contains(&world_id);
            WorldInfo {
                world_id,
                world_name,
                datacenter_id,
                datacenter_name,
                region_id: region_id.into(),
                region_name: region_name.to_string(),
                region_abbreviation: region_abbreviation.to_string(),
                is_cloud,
                hidden,
            }
        })
        .collect_vec();

        let china = get_china_datacenters(client).await.unwrap_or_else(|e| {
            log::error!("Failed to fetch China datacenters: {e:?}");
            HashMap::new()
        });
        worlds.retain_mut(|world| {
            if world.region_id != CHINA_REGION {
                return true;
            }
            let Some((id, name)) = china.get(&world.world_name) else {
                return false;
            };
            world.datacenter_id = *id;
            world.datacenter_name.clone_from(name);
            world.hidden = false;
            true
        });

        match get_taiwan_worlds(client).await {
            Ok(taiwan) => worlds.extend(taiwan),
            Err(e) => log::error!("Failed to fetch Taiwan worlds: {e:?}"),
        }
        Ok(worlds)
    }

    async fn get_db(pool: &PgPool) -> Result<Vec<Self::Element>, sqlx::Error> {
        db::world_info::get_worlds(pool).await
    }

    async fn upsert_db(pool: &PgPool, elements: Vec<Self::Element>) -> Result<(), sqlx::Error> {
        db::world_info::upsert_worlds(pool, elements).await
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datacenter {
    pub id: u16,
    pub name: String,
    pub region_id: u16,
    pub region_abbreviation: String,
}

impl Display for Datacenter {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.region_abbreviation)
    }
}

impl ChoiceParameter for Datacenter {
    fn list() -> Cow<'static, [poise::CommandParameterChoice]> {
        Cow::Borrowed(&get_data().datacenter_choices)
    }

    fn from_index(index: usize) -> Option<Self> {
        get_data().datacenters.get(index).cloned()
    }

    fn from_name(name: &str) -> Option<Self> {
        get_data()
            .datacenters
            .iter()
            .find(|dc| {
                dc.name.eq_ignore_ascii_case(name) || dc.to_string().eq_ignore_ascii_case(name)
            })
            .cloned()
    }

    fn name(&self) -> &'static str {
        "Datacenter"
    }

    fn localized_name(&self, _locale: &str) -> Option<&'static str> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub id: u16,
    pub name: String,
    pub datacenter: Datacenter,
}

impl World {
    pub(self) fn match_name(&self) -> String {
        format!(
            "{} {} {}",
            self.name, self.datacenter.name, self.datacenter.region_abbreviation
        )
    }
}

impl Display for World {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.datacenter.name)
    }
}

pub struct WorldData {
    pub datacenters: Vec<Datacenter>,
    pub datacenter_choices: Vec<poise::CommandParameterChoice>,
    pub worlds: Vec<World>,
    pub matcher: SkimMatcherV2,
}

#[async_trait]
impl GameData for WorldData {
    async fn new(pool: &PgPool, client: &Client) -> Result<Self, super::GameDataError> {
        let _s = Stopwatch::new("World Data Init");

        let worlds = WorldSheet::get_and_upsert(pool, client).await?;

        let datacenter_params = worlds
            .iter()
            .filter(|world| !world.hidden)
            .unique_by(|world| world.datacenter_id)
            .sorted_unstable_by_key(|world| world.datacenter_id)
            .sorted_by_key(|world| world.region_id)
            .map(|world| {
                let param = Datacenter {
                    id: world.datacenter_id,
                    name: world.datacenter_name.clone(),
                    region_id: world.region_id,
                    region_abbreviation: world.region_abbreviation.clone(),
                };
                (
                    param.clone(),
                    poise::CommandParameterChoice {
                        __non_exhaustive: (),
                        name: param.to_string().into(),
                        localizations: Cow::default(),
                    },
                )
            });

        let world_params = worlds
            .iter()
            .filter(|world| !world.hidden)
            .sorted_unstable_by_key(|world| world.world_id)
            .map(|world| World {
                id: world.world_id,
                name: world.world_name.clone(),
                datacenter: Datacenter {
                    id: world.datacenter_id,
                    name: world.datacenter_name.clone(),
                    region_id: world.region_id,
                    region_abbreviation: world.region_abbreviation.clone(),
                },
            });

        let dc_params: (Vec<Datacenter>, Vec<poise::CommandParameterChoice>) =
            datacenter_params.collect();

        Ok(WorldData {
            datacenters: dc_params.0,
            datacenter_choices: dc_params.1,
            worlds: world_params.collect(),
            matcher: SkimMatcherV2::default(),
        })
    }
}

impl WorldData {
    pub fn find_best_world_match(&self, query: &str) -> Vec<&World> {
        self.worlds
            .iter()
            .filter_map(|s| {
                self.matcher
                    .fuzzy_match(&s.match_name(), query)
                    .map(|score| (score, s))
            })
            .sorted_unstable_by_key(|(score, _)| -score)
            .map(|(_, s)| s)
            .collect_vec()
    }

    pub fn get_datacenter_by_id(&self, id: u16) -> Option<&Datacenter> {
        self.datacenters.iter().find(|dc| dc.id == id)
    }

    pub fn get_world_by_id(&self, id: u16) -> Option<&World> {
        self.worlds.iter().find(|world| world.id == id)
    }
}

impl_game_data!(WorldData, WORLD_DATA);
