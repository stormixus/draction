//! Pure formatting helpers ported from `RunsPanel.tsx`.
//!
//! These are the functions the React app defines at module scope:
//! `relativeTime`, `formatTime`, `duration` and `fileName`. Keeping them free of
//! iced types is what makes them testable.

use crate::i18n::Locale;
use chrono::{DateTime, Local, TimeZone, Utc};

/// `"5s ago"`, `"3m ago"`, `"2h ago"`, `"1d ago"` — `relativeTime`.
///
/// A timestamp in the future or an unparsable string collapses to `0s ago`,
/// which is what `Math.floor` of a negative second count renders in React too.
///
/// Korean uses its own units and word order: under ten seconds is `"방금 전"`,
/// then `"10초 전"`, `"5분 전"`, `"1시간 전"`, `"2일 전"`.
pub fn relative_time(iso: &str, now: DateTime<Utc>, locale: Locale) -> String {
    let Some(started) = parse(iso) else {
        return match locale {
            Locale::En => "0s ago".to_string(),
            Locale::Ko => "방금 전".to_string(),
        };
    };

    let secs = (now - started).num_seconds().max(0);
    match locale {
        Locale::En => {
            if secs < 60 {
                return format!("{secs}s ago");
            }
            let minutes = secs / 60;
            if minutes < 60 {
                return format!("{minutes}m ago");
            }
            let hours = minutes / 60;
            if hours < 24 {
                return format!("{hours}h ago");
            }
            format!("{}d ago", hours / 24)
        }
        Locale::Ko => {
            if secs < 10 {
                return "방금 전".to_string();
            }
            if secs < 60 {
                return format!("{secs}초 전");
            }
            let minutes = secs / 60;
            if minutes < 60 {
                return format!("{minutes}분 전");
            }
            let hours = minutes / 60;
            if hours < 24 {
                return format!("{hours}시간 전");
            }
            format!("{}일 전", hours / 24)
        }
    }
}

/// `"123ms"`, `"4.5s"`, `"2m 30s"` — `duration`.
///
/// An unfinished run measures against `now`, matching the React fallback.
///
/// Korean keeps the `ms` unit (a technical unit, like `GB`) and uses
/// `"4.5초"` / `"1분 5초"` for the larger scales.
pub fn duration(
    started: &str,
    finished: Option<&str>,
    now: DateTime<Utc>,
    locale: Locale,
) -> String {
    let Some(start) = parse(started) else {
        return "—".to_string();
    };
    let end = match finished {
        Some(raw) => parse(raw).unwrap_or(now),
        None => now,
    };

    let ms = (end - start).num_milliseconds().max(0);
    match locale {
        Locale::En => {
            if ms < 1000 {
                return format!("{ms}ms");
            }
            if ms < 60_000 {
                return format!("{:.1}s", ms as f64 / 1000.0);
            }
            format!("{}m {}s", ms / 60_000, (ms % 60_000) / 1000)
        }
        Locale::Ko => {
            if ms < 1000 {
                return format!("{ms}ms");
            }
            if ms < 60_000 {
                return format!("{:.1}초", ms as f64 / 1000.0);
            }
            format!("{}분 {}초", ms / 60_000, (ms % 60_000) / 1000)
        }
    }
}

/// The file name a run row shows — `fileName`.
///
/// Prefers the recorded name, then the path basename, then an em dash.
pub fn file_name(name: Option<&str>, path: Option<&str>) -> String {
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        return name.to_string();
    }
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        return std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
    }
    "—".to_string()
}

/// `"2026-05-04, 13:45:02"` — a locale-independent stand-in for
/// `new Date(iso).toLocaleString()`.
///
/// The React output depends on the browser locale; this keeps the iced port
/// stable and still readable under both locales. `date_format` picks the
/// date part's pattern — the three options the General pane offers; anything
/// unrecognized falls back to `YYYY-MM-DD`.
/// The time is shown in the computer's own time zone, as in the React app.
pub fn format_time(iso: &str, date_format: &str) -> String {
    format_time_in(iso, date_format, &Local)
}

fn format_time_in<Tz: TimeZone>(iso: &str, date_format: &str, zone: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let pattern = match date_format {
        "MM/DD/YYYY" => "%m/%d/%Y %H:%M:%S",
        "DD/MM/YYYY" => "%d/%m/%Y %H:%M:%S",
        _ => "%Y-%m-%d %H:%M:%S",
    };
    match parse(iso) {
        Some(at) => at.with_timezone(zone).format(pattern).to_string(),
        None => iso.to_string(),
    }
}

/// Parse an RFC 3339 timestamp, tolerating a trailing `Z`.
fn parse(iso: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(iso)
        .map(|at| at.with_timezone(&Utc))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap() + chrono::Duration::seconds(secs)
    }

    #[test]
    fn relative_time_picks_the_largest_unit() {
        let now = at(0);
        assert_eq!(relative_time(&at(-5).to_rfc3339(), now, Locale::En), "5s ago");
        assert_eq!(relative_time(&at(-59).to_rfc3339(), now, Locale::En), "59s ago");
        assert_eq!(relative_time(&at(-60).to_rfc3339(), now, Locale::En), "1m ago");
        assert_eq!(relative_time(&at(-3_599).to_rfc3339(), now, Locale::En), "59m ago");
        assert_eq!(relative_time(&at(-3_600).to_rfc3339(), now, Locale::En), "1h ago");
        assert_eq!(relative_time(&at(-86_399).to_rfc3339(), now, Locale::En), "23h ago");
        assert_eq!(relative_time(&at(-86_400).to_rfc3339(), now, Locale::En), "1d ago");
        assert_eq!(relative_time(&at(-259_200).to_rfc3339(), now, Locale::En), "3d ago");
    }

    #[test]
    fn korean_relative_time_uses_korean_units() {
        let now = at(0);
        // Under ten seconds is "just now", in both the fresh and the clamped case.
        assert_eq!(relative_time(&at(-5).to_rfc3339(), now, Locale::Ko), "방금 전");
        assert_eq!(relative_time(&at(30).to_rfc3339(), now, Locale::Ko), "방금 전");
        assert_eq!(relative_time(&at(-10).to_rfc3339(), now, Locale::Ko), "10초 전");
        assert_eq!(relative_time(&at(-59).to_rfc3339(), now, Locale::Ko), "59초 전");
        assert_eq!(relative_time(&at(-60).to_rfc3339(), now, Locale::Ko), "1분 전");
        assert_eq!(relative_time(&at(-300).to_rfc3339(), now, Locale::Ko), "5분 전");
        assert_eq!(relative_time(&at(-3_600).to_rfc3339(), now, Locale::Ko), "1시간 전");
        assert_eq!(relative_time(&at(-86_400).to_rfc3339(), now, Locale::Ko), "1일 전");
        assert_eq!(relative_time(&at(-172_800).to_rfc3339(), now, Locale::Ko), "2일 전");
    }

    #[test]
    fn relative_time_clamps_a_future_timestamp() {
        let now = at(0);
        assert_eq!(relative_time(&at(30).to_rfc3339(), now, Locale::En), "0s ago");
    }

    #[test]
    fn relative_time_falls_back_on_garbage() {
        let now = at(0);
        assert_eq!(relative_time("not a date", now, Locale::En), "0s ago");
        assert_eq!(relative_time("", now, Locale::En), "0s ago");
        assert_eq!(relative_time("not a date", now, Locale::Ko), "방금 전");
    }

    #[test]
    fn duration_uses_milliseconds_seconds_then_minutes() {
        let now = at(0);

        // Under a second stays in milliseconds. `at` works in whole seconds, so
        // the sub-second cases build their timestamps directly.
        assert_eq!(
            duration(&millis_ago(500).to_rfc3339(), None, now, Locale::En),
            "500ms"
        );
        // Under a minute renders with one decimal place.
        assert_eq!(
            duration(&millis_ago(4_500).to_rfc3339(), None, now, Locale::En),
            "4.5s"
        );
        assert_eq!(duration(&at(-10).to_rfc3339(), None, now, Locale::En), "10.0s");
        // A minute or more splits into minutes and seconds.
        assert_eq!(
            duration(&at(-150).to_rfc3339(), None, now, Locale::En),
            "2m 30s"
        );
    }

    #[test]
    fn korean_duration_uses_korean_units() {
        let now = at(0);
        // The `ms` unit stays; the larger scales use 초/분/초.
        assert_eq!(
            duration(&millis_ago(500).to_rfc3339(), None, now, Locale::Ko),
            "500ms"
        );
        assert_eq!(
            duration(&millis_ago(4_500).to_rfc3339(), None, now, Locale::Ko),
            "4.5초"
        );
        assert_eq!(duration(&at(-2).to_rfc3339(), None, now, Locale::Ko), "2.0초");
        assert_eq!(duration(&at(-65).to_rfc3339(), None, now, Locale::Ko), "1분 5초");
    }

    /// A timestamp `millis` milliseconds before the epoch used by [`at`].
    fn millis_ago(millis: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
            - chrono::Duration::milliseconds(millis)
    }

    #[test]
    fn duration_measures_an_open_run_against_now() {
        let now = at(0);
        let start = at(-90);
        assert_eq!(duration(&start.to_rfc3339(), None, now, Locale::En), "1m 30s");
    }

    #[test]
    fn duration_falls_back_on_a_bad_timestamp() {
        let now = at(0);
        assert_eq!(duration("nope", None, now, Locale::En), "—");
        assert_eq!(duration("nope", None, now, Locale::Ko), "—");
    }

    #[test]
    fn file_name_prefers_the_recorded_name() {
        assert_eq!(
            file_name(Some("a.txt"), Some("/inbox/2026/a.txt")),
            "a.txt"
        );
    }

    #[test]
    fn file_name_derives_from_the_path_basename() {
        assert_eq!(file_name(None, Some("/inbox/2026/b.md")), "b.md");
        assert_eq!(file_name(Some(""), Some("/inbox/c.pdf")), "c.pdf");
    }

    #[test]
    fn file_name_falls_back_to_an_em_dash() {
        assert_eq!(file_name(None, None), "—");
        assert_eq!(file_name(None, Some("")), "—");
    }

    #[test]
    fn file_name_keeps_the_whole_path_when_it_has_no_basename() {
        assert_eq!(file_name(None, Some("/")), "/");
    }

    #[test]
    fn format_time_is_stable_and_falls_back() {
        assert_eq!(format_time_in(&at(0).to_rfc3339(), "YYYY-MM-DD", &Utc), "2023-11-14 22:13:20");
        assert_eq!(format_time_in("raw", "YYYY-MM-DD", &Utc), "raw");
    }

    #[test]
    fn format_time_follows_the_date_format_setting() {
        let iso = at(0).to_rfc3339();
        assert_eq!(format_time_in(&iso, "MM/DD/YYYY", &Utc), "11/14/2023 22:13:20");
        assert_eq!(format_time_in(&iso, "DD/MM/YYYY", &Utc), "14/11/2023 22:13:20");
        // An unrecognized pattern falls back to the default.
        assert_eq!(format_time_in(&iso, "nonsense", &Utc), "2023-11-14 22:13:20");
    }

    #[test]
    fn format_time_converts_to_the_given_zone() {
        let seoul = chrono::FixedOffset::east_opt(9 * 3600).expect("valid offset");
        assert_eq!(
            format_time_in(&at(0).to_rfc3339(), "YYYY-MM-DD", &seoul),
            "2023-11-15 07:13:20"
        );
    }
}
