//! Timestamps are stored as fixed-width RFC 3339 UTC strings
//! (`2026-11-28T13:00:00.123Z`, the same shape as JS `toISOString()`), so they
//! compare correctly as strings.

use time::{
    OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339, macros::format_description,
};

const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

pub fn format(t: OffsetDateTime) -> String {
    t.to_offset(UtcOffset::UTC)
        .format(FORMAT)
        .expect("formattable timestamp")
}

pub fn now() -> String {
    format(OffsetDateTime::now_utc())
}

pub fn now_plus(d: time::Duration) -> String {
    format(OffsetDateTime::now_utc() + d)
}

/// Parses any RFC 3339 timestamp and returns it in canonical form.
pub fn normalize(s: &str) -> Option<String> {
    OffsetDateTime::parse(s, &Rfc3339).ok().map(format)
}

pub fn parse(s: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(s, &Rfc3339).ok()
}

pub fn today() -> String {
    let d = OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}
