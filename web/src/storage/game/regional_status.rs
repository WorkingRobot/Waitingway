use crate::models::world_status::{ChinaStatusResponse, WorldStatusWorldInfo};
use anyhow::Context;
use reqwest::Client;
use std::time::Duration;

pub const REGIONAL_TIMEOUT: Duration = Duration::from_secs(10);

pub const ONLINE: i16 = 1;
pub const MAINTENANCE: i16 = 3;
pub const STANDARD: i16 = 0;
pub const PREFERRED_PLUS: i16 = 1;
pub const PREFERRED: i16 = 2;

pub async fn get_china_status(client: &Client) -> reqwest::Result<ChinaStatusResponse> {
    client
        .get("https://ff14act.web.sdo.com/api/serverStatus/getServerStatus")
        .timeout(REGIONAL_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> anyhow::Result<&'a str> {
    let (_, rest) = text.split_once(start).context(format!("Missing {start}"))?;
    Ok(rest.split_once(end).context(format!("Missing {end}"))?.0)
}

fn span<'a>(item: &'a str, class: &str) -> anyhow::Result<&'a str> {
    let (_, rest) = item.split_once(class).context(format!("Missing {class}"))?;
    between(rest, "<span>", "</span>")
}

pub async fn get_taiwan_status(client: &Client) -> anyhow::Result<Vec<WorldStatusWorldInfo>> {
    let html = client
        .get("https://www.ffxiv.com.tw/web/worldstatus/index.aspx")
        .timeout(REGIONAL_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let worlds = html
        .split(r#"<div class="item">"#)
        .skip(1)
        .map(|item| {
            let status = match between(item, r#"<i class=""#, r#"""#)? {
                "active" => ONLINE,
                "maint" => MAINTENANCE,
                s => anyhow::bail!("Unknown Taiwan status {s}"),
            };
            let (category, create) = match span(item, "world_category")? {
                "一般" => (STANDARD, true),
                "優待" => (PREFERRED, true),
                "特別優待" => (PREFERRED_PLUS, true),
                "擁擠" => (STANDARD, false),
                c => anyhow::bail!("Unknown Taiwan category {c}"),
            };
            Ok(WorldStatusWorldInfo {
                name: span(item, "world_name")?.to_string(),
                status,
                category,
                create,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    anyhow::ensure!(!worlds.is_empty(), "No Taiwan worlds found");
    Ok(worlds)
}
