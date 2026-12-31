use konst::result;
use serde::Serialize;
use time::{Duration, OffsetDateTime};

use crate::middleware::version::UserAgentVersion;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Platform error")]
    PlatformError(#[from] anyhow::Error),
}

type Result<T> = std::result::Result<T, Error>;

#[cfg(target_os = "windows")]
pub fn process_start_time() -> Result<OffsetDateTime> {
    use nt_time::FileTime;
    use time::UtcDateTime;
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };

    unsafe {
        let mut creation_time = FILETIME::default();
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation_time,
            &mut FILETIME::default(),
            &mut FILETIME::default(),
            &mut FILETIME::default(),
        )
        .map_err(anyhow::Error::from)?;
        Ok(UtcDateTime::try_from(FileTime::from_high_low(
            creation_time.dwHighDateTime,
            creation_time.dwLowDateTime,
        ))
        .map_err(anyhow::Error::from)?
        .into())
    }
}

#[cfg(target_os = "linux")]
pub fn process_start_time() -> Result<OffsetDateTime> {
    use procfs::{boot_time_secs, process::Process, ticks_per_second};

    Ok(Process::myself()
        .and_then(|p| p.stat())
        .and_then(|stat| {
            let seconds_since_boot = stat.starttime as f64 / ticks_per_second() as f64;

            Ok(OffsetDateTime::UNIX_EPOCH
                + Duration::seconds(boot_time_secs()? as i64)
                + Duration::seconds_f64(seconds_since_boot))
        })
        .map_err(anyhow::Error::from)?)
}

pub fn process_uptime() -> Result<Duration> {
    Ok(OffsetDateTime::now_utc() - process_start_time()?)
}

#[derive(Debug, Serialize)]
pub struct VersionData {
    pub name: &'static str,
    pub authors: &'static str,
    pub description: &'static str,
    pub repository: &'static str,
    pub profile: &'static str,
    pub version: &'static str,
    pub version_major: u32,
    pub version_minor: u32,
    pub version_patch: u32,
    pub supported_version: &'static str,
    pub supported_version_major: u32,
    pub supported_version_minor: u32,
    pub supported_version_patch: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub build_time: time::OffsetDateTime,
}

pub const VERSION_DATA: VersionData = VersionData {
    name: env!("CARGO_PKG_NAME"),
    authors: env!("CARGO_PKG_AUTHORS"),
    description: env!("CARGO_PKG_DESCRIPTION"),
    repository: env!("CARGO_PKG_REPOSITORY"),
    profile: env!("PROFILE"),
    version: env!("CARGO_PKG_VERSION"),
    version_major: parse_u32(env!("CARGO_PKG_VERSION_MAJOR")),
    version_minor: parse_u32(env!("CARGO_PKG_VERSION_MINOR")),
    version_patch: parse_u32(env!("CARGO_PKG_VERSION_PATCH")),
    supported_version: env!("SUPPORTED_VERSION"),
    supported_version_major: parse_u32(env!("SUPPORTED_VERSION_MAJOR")),
    supported_version_minor: parse_u32(env!("SUPPORTED_VERSION_MINOR")),
    supported_version_patch: parse_u32(env!("SUPPORTED_VERSION_PATCH")),
    build_time: result::ok!(time::OffsetDateTime::from_unix_timestamp(result::unwrap!(
        i64::from_str_radix(env!("BUILD_TIMESTAMP"), 10)
    )))
    .unwrap(),
};

const fn parse_u32(s: &str) -> u32 {
    result::ok!(u32::from_str_radix(s, 10)).unwrap()
}

pub fn version() -> UserAgentVersion {
    UserAgentVersion {
        major: VERSION_DATA.version_major,
        minor: VERSION_DATA.version_minor,
        patch: VERSION_DATA.version_patch,
        configuration: titlecase::titlecase(VERSION_DATA.profile),
    }
}
