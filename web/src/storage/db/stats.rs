use crate::models::{
    duty_db::DbRouletteRole,
    stats::{DbDutyDetail, DbDutyJoins, DbDutyStats},
    summary::RegionSummary,
};
use sqlx::{postgres::PgQueryResult, Error, PgPool};

use super::wrappers::{DatabaseDateTime, DatabaseU16};

pub async fn refresh_duty_stats(pool: &PgPool) -> Result<PgQueryResult, Error> {
    sqlx::query!(r#"REFRESH MATERIALIZED VIEW CONCURRENTLY duty_stats"#)
        .execute(pool)
        .await
}

pub async fn refresh_duty_details(pool: &PgPool) -> Result<PgQueryResult, Error> {
    sqlx::query!(r#"REFRESH MATERIALIZED VIEW CONCURRENTLY duty_details"#)
        .execute(pool)
        .await
}

pub async fn refresh_duty_joins(pool: &PgPool) -> Result<PgQueryResult, Error> {
    sqlx::query!(r#"REFRESH MATERIALIZED VIEW CONCURRENTLY duty_joins"#)
        .execute(pool)
        .await
}

pub async fn get_duty_regions(pool: &PgPool) -> Result<Vec<RegionSummary>, Error> {
    sqlx::query!(
        r#"SELECT DISTINCT region_id, region_name, region_abbreviation
        FROM worlds
        WHERE region_id IN (SELECT region_id FROM duty_stats)
        ORDER BY region_id"#
    )
    .fetch_all(pool)
    .await
    .map(|regions| {
        regions
            .into_iter()
            .map(|r| RegionSummary {
                id: r.region_id as u16,
                name: r.region_name,
                abbreviation: r.region_abbreviation,
            })
            .collect()
    })
}

pub async fn get_duty_stats(pool: &PgPool, region_id: u16) -> Result<Vec<DbDutyStats>, Error> {
    sqlx::query_as!(
        DbDutyStats,
        r#"SELECT
            roulette_id, content_id, role AS "role: DbRouletteRole", hour,
            queues, pops, wait, slow_wait, last_pop AS "last_pop: DatabaseDateTime"
        FROM duty_stats
        WHERE region_id = $1
        ORDER BY roulette_id, content_id, role, hour NULLS FIRST"#,
        DatabaseU16(region_id).as_db()
    )
    .fetch_all(pool)
    .await
}

pub async fn get_duty_details(pool: &PgPool, region_id: u16) -> Result<Vec<DbDutyDetail>, Error> {
    sqlx::query_as!(
        DbDutyDetail,
        r#"SELECT
            kind, roulette_id, content_id, role AS "role: DbRouletteRole", bucket, queues, waits
        FROM duty_details
        WHERE region_id = $1
        ORDER BY kind, bucket, queues DESC"#,
        DatabaseU16(region_id).as_db()
    )
    .fetch_all(pool)
    .await
}

pub async fn get_duty_joins(pool: &PgPool, region_id: u16) -> Result<Vec<DbDutyJoins>, Error> {
    sqlx::query_as!(
        DbDutyJoins,
        r#"SELECT roulette_id, queues, enabled, pops, in_progress FROM duty_joins WHERE region_id = $1"#,
        DatabaseU16(region_id).as_db()
    )
    .fetch_all(pool)
    .await
}
