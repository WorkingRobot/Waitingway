use super::{duty::RouletteRole, duty_db::DbRouletteRole};
use crate::storage::db::wrappers::DatabaseDateTime;
use serde::Serialize;

#[derive(Debug, sqlx::FromRow)]
pub struct DbDutyStats {
    pub roulette_id: Option<i16>,
    pub content_id: Option<i16>,
    pub role: Option<DbRouletteRole>,
    pub hour: Option<i16>,
    pub queues: Option<i64>,
    pub pops: Option<i64>,
    pub wait: Option<f64>,
    pub slow_wait: Option<f64>,
    pub last_pop: Option<DatabaseDateTime>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct DbDutyDetail {
    pub kind: Option<String>,
    pub roulette_id: Option<i16>,
    pub content_id: Option<i16>,
    pub role: Option<DbRouletteRole>,
    pub bucket: Option<i16>,
    pub queues: Option<i64>,
    pub waits: Option<Vec<f64>>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct DbDutyJoins {
    pub roulette_id: Option<i16>,
    pub queues: Option<i64>,
    pub enabled: Option<i64>,
    pub pops: Option<i64>,
    pub in_progress: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct RegionDutyStats {
    pub level_cap: Option<u8>,
    pub first_week: String,
    pub patches: Vec<Patch>,
    pub trends: DutyTrends,
    pub queues: Vec<DutyStats>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Patch {
    pub name: String,
    pub date: String,
}

#[derive(Debug, Default, Serialize)]
pub struct DutyTrends {
    pub queues: i64,
    pub specific_duties: i64,
    pub jobs: Vec<JobPlayers>,
    pub hours: [Option<i64>; 24],
    pub wait_shapes: Vec<WaitShape>,
}

#[derive(Debug, Serialize)]
pub struct WaitShape {
    pub role: Option<RouletteRole>,
    pub hours: [f64; 24],
}

#[derive(Debug, Serialize)]
pub struct JobPlayers {
    pub id: u8,
    pub name: String,
    pub role: Option<RouletteRole>,
    pub players: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueId {
    RouletteId(u16),
    ContentId(u16),
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueInfo {
    pub name: String,
    pub level: u8,
    pub pvp: bool,
    #[serde(skip)]
    pub sort_key: (u16, u16),
    #[serde(rename = "type")]
    pub content_type: QueueType,
    pub image: u32,
    pub expansion: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueType {
    pub name: String,
    pub icon: u32,
}

#[derive(Debug, Serialize)]
pub struct DutyStats {
    #[serde(flatten)]
    pub id: QueueId,
    #[serde(flatten)]
    pub info: Option<QueueInfo>,
    pub content_ids: Option<Vec<u16>>,
    pub roles: Vec<DutyRoleStats>,
    pub duties: Option<DutySplit>,
    pub duties_at_cap: Option<DutySplit>,
    pub joins: Option<JoinStats>,
}

#[derive(Debug, Default, Serialize)]
pub struct DutyRoleStats {
    pub role: Option<RouletteRole>,
    pub players: Option<i64>,
    pub queues: i64,
    pub pops: Option<i64>,
    pub repopped: Option<i64>,
    pub last_pop: Option<DatabaseDateTime>,
    #[serde(flatten)]
    pub wait: Option<WaitStats>,
    pub hours: [Option<HourStats>; 24],
    pub spreads: [Option<Vec<f64>>; 24],
    pub positions: [Option<f64>; 24],
    pub weeks: [Option<f64>; 12],
    pub by_position: Vec<BucketWait>,
    pub by_estimate: Vec<BucketWait>,
    pub remaining: Vec<BucketWait>,
    pub time_in_queue: Option<f64>,
    pub party: Comparison<i64>,
    pub party_wait: Comparison<f64>,
    pub join_wait: Comparison<f64>,
    pub language_wait: Comparison<f64>,
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct WaitStats {
    pub wait: f64,
    pub slow_wait: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct HourStats {
    pub pops: i64,
    #[serde(flatten)]
    pub wait: Option<WaitStats>,
}

#[derive(Debug, Serialize)]
pub struct BucketWait {
    pub from: i16,
    pub wait: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct Comparison<T> {
    pub yes: Option<T>,
    pub no: Option<T>,
}

impl<T> Comparison<T> {
    pub fn set(&mut self, bucket: i16, value: T) {
        if bucket == 0 {
            self.no = Some(value);
        } else {
            self.yes = Some(value);
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct DutySplit {
    pub queues: i64,
    pub duties: Vec<DutyCount>,
    pub expansions: Vec<ExpansionCount>,
}

impl DutySplit {
    pub fn with_coverage(mut self) -> Option<Self> {
        if self.queues < 100 {
            return None;
        }
        let share = |shown: i64| shown as f64 / self.queues as f64;
        let duties = share(self.duties.iter().map(|d| d.queues).sum());
        let expansions = share(self.expansions.iter().map(|e| e.queues).sum());
        if duties < 0.6 || self.duties.len() == 1 {
            self.duties.clear();
        }
        if expansions < 0.95 {
            self.expansions.clear();
        }
        Some(self)
    }
}

#[derive(Debug, Serialize)]
pub struct DutyCount {
    pub content_id: u16,
    pub name: String,
    pub level: Option<u8>,
    pub queues: i64,
}

#[derive(Debug, Serialize)]
pub struct ExpansionCount {
    pub id: u16,
    pub name: String,
    pub queues: i64,
}

#[derive(Debug, Serialize)]
pub struct JoinStats {
    pub queues: i64,
    pub enabled: i64,
    pub pops: i64,
    pub in_progress: i64,
}

impl From<DbDutyJoins> for JoinStats {
    fn from(db: DbDutyJoins) -> Self {
        Self {
            queues: db.queues.unwrap_or_default(),
            enabled: db.enabled.unwrap_or_default(),
            pops: db.pops.unwrap_or_default(),
            in_progress: db.in_progress.unwrap_or_default(),
        }
    }
}
