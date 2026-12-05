//! Minimal RFC 5545 RRULE support for reminders/tasks.
//!
//! MVP supports FREQ=DAILY|WEEKLY|MONTHLY with optional INTERVAL, COUNT and
//! UNTIL. BYDAY/ordinal rules are recognised but not expandable yet.

use chrono::{DateTime, Datelike, Duration, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RRule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    pub until: Option<DateTime<Utc>>,
    pub by_day: Vec<Weekday>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Mo,
    Tu,
    We,
    Th,
    Fr,
    Sa,
    Su,
}

#[derive(Debug, thiserror::Error)]
pub enum RRuleError {
    #[error("unsupported or invalid RRULE: {0}")]
    Invalid(String),
}

/// Parse an RRULE string like `FREQ=WEEKLY;INTERVAL=2;COUNT=4`.
pub fn parse(s: &str) -> Result<RRule, RRuleError> {
    let trimmed = s.trim();
    let body = trimmed.strip_prefix("RRULE:").unwrap_or(trimmed);
    let mut freq = None;
    let mut interval = 1u32;
    let mut count = None;
    let mut until = None;
    let mut by_day = Vec::new();

    for part in body.split(';') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| RRuleError::Invalid(part.to_string()))?;
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match v.to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    other => return Err(RRuleError::Invalid(format!("FREQ={}", other))),
                });
            }
            "INTERVAL" => {
                interval = v
                    .parse::<u32>()
                    .map_err(|_| RRuleError::Invalid(format!("INTERVAL={}", v)))?;
                if interval == 0 {
                    interval = 1;
                }
            }
            "COUNT" => {
                count = Some(
                    v.parse::<u32>()
                        .map_err(|_| RRuleError::Invalid(format!("COUNT={}", v)))?,
                );
            }
            "UNTIL" => {
                // Accept YYYYMMDD or RFC3339.
                until = parse_until(v)?;
            }
            "BYDAY" => {
                for d in v.split(',') {
                    if let Some(w) = parse_weekday(d) {
                        by_day.push(w);
                    }
                }
            }
            _ => {}
        }
    }

    let freq = freq.ok_or_else(|| RRuleError::Invalid("missing FREQ".into()))?;
    Ok(RRule {
        freq,
        interval,
        count,
        until,
        by_day,
    })
}

fn parse_until(v: &str) -> Result<Option<DateTime<Utc>>, RRuleError> {
    if v.is_empty() {
        return Ok(None);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(v) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    // Compact iCalendar form: YYYYMMDDTHHMMSSZ
    if v.len() == 16 && v.as_bytes()[8] == b'T' {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%SZ") {
            return Ok(Some(DateTime::from_naive_utc_and_offset(dt, Utc)));
        }
    }
    // YYYYMMDD (all-day); treat as end of day UTC.
    if v.len() == 8 {
        let y: i32 = v[0..4].parse().map_err(|_| RRuleError::Invalid(v.into()))?;
        let m: u32 = v[4..6].parse().map_err(|_| RRuleError::Invalid(v.into()))?;
        let d: u32 = v[6..8].parse().map_err(|_| RRuleError::Invalid(v.into()))?;
        if let Some(nd) = chrono::NaiveDate::from_ymd_opt(y, m, d) {
            let dt = nd.and_hms_opt(23, 59, 59).unwrap();
            return Ok(Some(DateTime::from_naive_utc_and_offset(dt, Utc)));
        }
    }
    Err(RRuleError::Invalid(format!("UNTIL={}", v)))
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    // strip leading ordinal like "+1MO" / "-1FR"
    let letters: String = s.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    match letters.to_ascii_uppercase().as_str() {
        "MO" => Some(Weekday::Mo),
        "TU" => Some(Weekday::Tu),
        "WE" => Some(Weekday::We),
        "TH" => Some(Weekday::Th),
        "FR" => Some(Weekday::Fr),
        "SA" => Some(Weekday::Sa),
        "SU" => Some(Weekday::Su),
        _ => None,
    }
}

impl RRule {
    /// First occurrence strictly after `after`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let step = match self.freq {
            Freq::Daily => Duration::days(self.interval as i64),
            Freq::Weekly => Duration::days(7 * self.interval as i64),
            Freq::Monthly => {
                // month arithmetic on the calendar
                return self.next_monthly(after);
            }
        };
        let mut cursor = after + step;
        if let Some(until) = self.until {
            if cursor > until {
                return None;
            }
        }
        // If BYDAY is set for weekly rules, advance to the next matching day.
        if self.freq == Freq::Weekly && !self.by_day.is_empty() {
            for _ in 0..14 {
                if self.by_day.iter().any(|w| weekday_matches(cursor, *w)) {
                    break;
                }
                cursor += Duration::days(1);
            }
        }
        Some(cursor)
    }

    fn next_monthly(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let mut year = after.year();
        let mut month = after.month();
        for _ in 0..self.interval.max(1) {
            month += 1;
            if month > 12 {
                month = 1;
                year += 1;
            }
        }
        // clamp day to month length
        let max_day = days_in_month(year, month);
        let day = after.day().min(max_day);
        let dt = chrono::NaiveDate::from_ymd_opt(year, month, day)?.and_time(after.time());
        let out = DateTime::from_naive_utc_and_offset(dt, Utc);
        if let Some(until) = self.until {
            if out > until {
                return None;
            }
        }
        Some(out)
    }

    /// Expand up to `n` occurrences after `after`.
    pub fn expand(&self, after: DateTime<Utc>, n: usize) -> Vec<DateTime<Utc>> {
        let mut out = Vec::new();
        let mut cursor = after;
        let mut produced = 0u32;
        let limit = self.count.unwrap_or(u32::MAX);
        while out.len() < n && produced < limit {
            match self.next_after(cursor) {
                Some(next) => {
                    out.push(next);
                    cursor = next;
                    produced += 1;
                }
                None => break,
            }
        }
        out
    }
}

fn weekday_matches(dt: DateTime<Utc>, w: Weekday) -> bool {
    match w {
        Weekday::Mo => dt.weekday() == chrono::Weekday::Mon,
        Weekday::Tu => dt.weekday() == chrono::Weekday::Tue,
        Weekday::We => dt.weekday() == chrono::Weekday::Wed,
        Weekday::Th => dt.weekday() == chrono::Weekday::Thu,
        Weekday::Fr => dt.weekday() == chrono::Weekday::Fri,
        Weekday::Sa => dt.weekday() == chrono::Weekday::Sat,
        Weekday::Su => dt.weekday() == chrono::Weekday::Sun,
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn parse_daily_interval() {
        let r = parse("FREQ=DAILY;INTERVAL=3").unwrap();
        assert_eq!(r.freq, Freq::Daily);
        assert_eq!(r.interval, 3);
    }

    #[test]
    fn daily_expands() {
        let r = parse("RRULE:FREQ=DAILY;COUNT=3").unwrap();
        let out = r.expand(dt("2026-01-01T09:00:00Z"), 5);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], dt("2026-01-02T09:00:00Z"));
        assert_eq!(out[1], dt("2026-01-03T09:00:00Z"));
    }

    #[test]
    fn weekly_expands() {
        let r = parse("FREQ=WEEKLY;INTERVAL=1").unwrap();
        let out = r.expand(dt("2026-01-01T09:00:00Z"), 2);
        assert_eq!(out[0], dt("2026-01-08T09:00:00Z"));
        assert_eq!(out[1], dt("2026-01-15T09:00:00Z"));
    }

    #[test]
    fn monthly_clamps_day() {
        let r = parse("FREQ=MONTHLY;COUNT=2").unwrap();
        // Jan 31 -> Feb 28 (2026 not leap) -> Mar 28
        let out = r.expand(dt("2026-01-31T08:00:00Z"), 3);
        assert_eq!(out[0], dt("2026-02-28T08:00:00Z"));
    }

    #[test]
    fn until_stops_expansion() {
        let r = parse("FREQ=DAILY;UNTIL=20260103T235959Z").unwrap();
        let out = r.expand(dt("2026-01-01T09:00:00Z"), 5);
        assert_eq!(out.len(), 2); // Jan 2, Jan 3
    }

    #[test]
    fn invalid_freq_errors() {
        assert!(parse("FREQ=YEARLY").is_err());
        assert!(parse("").is_err());
    }
}
