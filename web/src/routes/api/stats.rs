use crate::{
    cache::{cached_response, CacheKey},
    models::stats::{
        BucketWait, DbDutyDetail, DbDutyJoins, DbDutyStats, DutyCount, DutyRoleStats, DutySplit,
        DutyStats, DutyTrends, ExpansionCount, HourStats, JobPlayers, QueueId, QueueInfo,
        RegionDutyStats,
        WaitShape, WaitStats,
    },
    storage::{
        db,
        game::{
            content::{self, ContentData},
            jobs, patches,
            worlds::CHINA_REGION,
        },
        redis::client::RedisClient,
    },
};
use actix_web::{
    dev::HttpServiceFactory, error::ErrorInternalServerError, get, web, HttpResponse, Result,
};
use sqlx::PgPool;
use std::collections::BTreeMap;
use time::{macros::date, Date, Duration, OffsetDateTime};

const FIRST_MONDAY: Date = date!(1970 - 01 - 05);

pub fn service() -> impl HttpServiceFactory {
    web::scope("/stats")
        .service(get_duty_regions)
        .service(get_duty_stats)
}

#[get("/duty/")]
async fn get_duty_regions(
    pool: web::Data<PgPool>,
    cache: web::Data<RedisClient>,
) -> Result<HttpResponse> {
    cached_response((**cache).clone(), CacheKey::DutyRegions, || async {
        db::stats::get_duty_regions(&pool)
            .await
            .map_err(ErrorInternalServerError)
    })
    .await
}

#[get("/duty/{region_id}/")]
async fn get_duty_stats(
    pool: web::Data<PgPool>,
    cache: web::Data<RedisClient>,
    region_id: web::Path<u16>,
) -> Result<HttpResponse> {
    cached_response(
        (**cache).clone(),
        CacheKey::DutyStats(*region_id),
        || async {
            let stats = db::stats::get_duty_stats(&pool, *region_id);
            let details = db::stats::get_duty_details(&pool, *region_id);
            let joins = db::stats::get_duty_joins(&pool, *region_id);
            match tokio::try_join!(stats, details, joins) {
                Ok((stats, details, joins)) => {
                    Ok(construct_duty_stats(*region_id, stats, details, joins))
                }
                Err(e) => Err(ErrorInternalServerError(e)),
            }
        },
    )
    .await
}

fn construct_duty_stats(
    region_id: u16,
    stats: Vec<DbDutyStats>,
    details: Vec<DbDutyDetail>,
    joins: Vec<DbDutyJoins>,
) -> RegionDutyStats {
    let content = content::get_data();
    let today = OffsetDateTime::now_utc().date();
    let first_week = (today - FIRST_MONDAY).whole_weeks() - 12;
    let first_week_date = FIRST_MONDAY + Duration::weeks(first_week);

    let mut queues = BTreeMap::new();
    for row in stats {
        add_stats(&mut queues, &content, row);
    }

    let mut trends = DutyTrends::default();
    for row in details {
        if let Some(id) = queue_id(row.roulette_id, row.content_id) {
            add_detail(&mut queues, &content, id, first_week, row);
        } else {
            add_trend(&mut trends, row);
        }
    }
    for row in joins {
        if let Some(id) = queue_id(row.roulette_id, None) {
            queue(&mut queues, &content, id).joins = Some(row.into());
        }
    }

    queues.retain(|_, queue| !queue.roles.is_empty());
    for queue in queues.values_mut() {
        queue.duties = queue.duties.take().and_then(DutySplit::with_coverage);
        queue.duties_at_cap = queue
            .duties_at_cap
            .take()
            .and_then(DutySplit::with_coverage);
    }

    let patches = if region_id < CHINA_REGION {
        let first_week = first_week_date.to_string();
        patches::get_data()
            .patches
            .iter()
            .filter(|p| p.date >= first_week)
            .cloned()
            .collect()
    } else {
        vec![]
    };

    let mut queues: Vec<_> = queues.into_values().filter(|q| q.info.is_some()).collect();
    queues.sort_by_key(|q| q.info.as_ref().map(|i| i.sort_key));

    RegionDutyStats {
        level_cap: content.content.values().map(|c| c.info.level).max(),
        first_week: first_week_date.to_string(),
        patches,
        trends,
        queues,
    }
}

fn queue_id(roulette_id: Option<i16>, content_id: Option<i16>) -> Option<QueueId> {
    match (roulette_id, content_id) {
        (Some(id), _) => Some(QueueId::RouletteId(id as u16)),
        (None, Some(id)) => Some(QueueId::ContentId(id as u16)),
        (None, None) => None,
    }
}

fn queue<'a>(
    queues: &'a mut BTreeMap<QueueId, DutyStats>,
    content: &ContentData,
    id: QueueId,
) -> &'a mut DutyStats {
    queues.entry(id).or_insert_with(|| {
        let (info, content_ids) = match id {
            QueueId::RouletteId(id) => (
                content.get_roulette_by_id(id as u8).map(|r| r.info.clone()),
                None,
            ),
            QueueId::ContentId(id) => {
                let duty = content.get_content_by_id(id);
                (
                    duty.map(|c| QueueInfo {
                        name: c.duty_name.clone(),
                        ..c.info.clone()
                    }),
                    duty.map(|c| content.get_duty_content_ids(c)),
                )
            }
        };
        DutyStats {
            id,
            info,
            content_ids,
            roles: vec![],
            duties: None,
            duties_at_cap: None,
            joins: None,
        }
    })
}

fn add_stats(queues: &mut BTreeMap<QueueId, DutyStats>, content: &ContentData, row: DbDutyStats) {
    let Some(id) = queue_id(row.roulette_id, row.content_id) else {
        return;
    };
    let queue = queue(queues, content, id);
    let wait = row
        .wait
        .zip(row.slow_wait)
        .map(|(wait, slow_wait)| WaitStats {
            wait: wait.round(),
            slow_wait: slow_wait.round(),
        });
    if let Some(hour) = row.hour {
        if let (Some(role), Some(pops)) = (queue.roles.last_mut(), row.pops) {
            role.hours[hour as usize] = Some(HourStats { pops, wait });
        }
    } else {
        queue.roles.push(DutyRoleStats {
            role: row.role.map(Into::into),
            queues: row.queues.unwrap_or_default(),
            pops: row.pops,
            last_pop: row.last_pop,
            wait,
            ..Default::default()
        });
    }
}

fn add_detail(
    queues: &mut BTreeMap<QueueId, DutyStats>,
    content: &ContentData,
    id: QueueId,
    first_week: i64,
    row: DbDutyDetail,
) {
    let queue = queue(queues, content, id);
    let kind = row.kind.as_deref().unwrap_or_default();
    let count = row.queues.unwrap_or_default();
    let bucket = row.bucket.unwrap_or_default();

    match kind {
        "contents" => queue.duties.get_or_insert_default().queues = count,
        "contents_cap" => queue.duties_at_cap.get_or_insert_default().queues = count,
        "content" | "content_cap" => {
            let split = if kind == "content" {
                &mut queue.duties
            } else {
                &mut queue.duties_at_cap
            };
            let content_id = row.content_id.unwrap_or_default() as u16;
            split.get_or_insert_default().duties.push(DutyCount {
                content_id,
                name: content.get_duty_name(content_id),
                level: content.get_content_by_id(content_id).map(|c| c.info.level),
                queues: count,
            });
        }
        "expansion" | "expansion_cap" => {
            let split = if kind == "expansion" {
                &mut queue.duties
            } else {
                &mut queue.duties_at_cap
            };
            if let Some(name) = content.get_expansion_name(bucket as u16) {
                split
                    .get_or_insert_default()
                    .expansions
                    .push(ExpansionCount {
                        id: bucket as u16,
                        name: name.to_string(),
                        queues: count,
                    });
            }
        }
        _ => {
            let role = row.role.map(Into::into);
            if let Some(role) = queue.roles.iter_mut().find(|r| r.role == role) {
                add_role_detail(role, kind, bucket, count, first_week, row.waits);
            }
        }
    }
}

fn add_role_detail(
    role: &mut DutyRoleStats,
    kind: &str,
    bucket: i16,
    count: i64,
    first_week: i64,
    waits: Option<Vec<f64>>,
) {
    let waits = waits.map(|w| w.into_iter().map(f64::round).collect::<Vec<_>>());
    let Some(wait) = waits.as_ref().and_then(|w| w.first().copied()) else {
        match kind {
            "players" => role.players = Some(count),
            "repopped" => role.repopped = Some(count),
            "makeup" => role.party.set(bucket, count),
            _ => {}
        }
        return;
    };
    let by_bucket = BucketWait { from: bucket, wait };
    match kind {
        "spread" => role.spreads[bucket as usize] = waits,
        "line" => role.positions[bucket as usize] = Some(wait),
        "week" => {
            let week = usize::try_from(i64::from(bucket) - first_week).ok();
            if let Some(week) = week.and_then(|w| role.weeks.get_mut(w)) {
                *week = Some(wait);
            }
        }
        "position" => role.by_position.push(by_bucket),
        "estimate" => role.by_estimate.push(by_bucket),
        "remaining" => role.remaining.push(by_bucket),
        "waiting" => role.time_in_queue = Some(wait),
        "party" => role.party_wait.set(bucket, wait),
        "join" => role.join_wait.set(bucket, wait),
        "language" => role.language_wait.set(bucket, wait),
        _ => {}
    }
}

fn add_trend(trends: &mut DutyTrends, row: DbDutyDetail) {
    let count = row.queues.unwrap_or_default();
    let bucket = row.bucket.unwrap_or_default();
    match row.kind.as_deref().unwrap_or_default() {
        "total" => trends.queues = count,
        "specific" => trends.specific_duties = count,
        "hour" => trends.hours[bucket as usize] = Some(count),
        "job" => {
            if let Some(job) = jobs::get_data().get_job_by_id(bucket as u8) {
                trends.jobs.push(JobPlayers {
                    id: job.id,
                    name: job.abbreviation.clone(),
                    role: job.role,
                    players: count,
                });
            }
        }
        "shape" => {
            let role = row.role.map(Into::into);
            let shape = row
                .waits
                .and_then(|w| w.first().copied())
                .unwrap_or_default();
            let index = trends.wait_shapes.iter().position(|s| s.role == role);
            let index = index.unwrap_or_else(|| {
                trends.wait_shapes.push(WaitShape {
                    role,
                    hours: [0.0; 24],
                });
                trends.wait_shapes.len() - 1
            });
            trends.wait_shapes[index].hours[bucket as usize] = shape;
        }
        _ => {}
    }
}
