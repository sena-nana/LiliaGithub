//! 时间与数量的短文案。

use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// GitHub 返回的 UTC 时间(`2026-01-02T03:04:05Z`)换成 Unix 秒。
pub fn parse_github_time(value: &str) -> Option<i64> {
    let part = |range: Range<usize>| value.get(range)?.parse::<i64>().ok();
    if !value.ends_with('Z') {
        return None;
    }
    let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
    let (hour, minute, second) = (part(11..13)?, part(14..16)?, part(17..19)?);
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Unix 秒写成 GitHub 使用的 UTC 时间。
pub fn github_time(timestamp: i64) -> String {
    let (year, month, day) = civil_from_days(timestamp.div_euclid(86_400));
    let seconds = timestamp.rem_euclid(86_400);
    format!(
        "{year}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3_600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn relative_time(timestamp: i64) -> String {
    relative_time_at(timestamp, now_seconds())
}

fn relative_time_at(timestamp: i64, now: i64) -> String {
    let elapsed = (now - timestamp).max(0);
    match elapsed {
        0..60 => "刚刚".to_owned(),
        60..3_600 => format!("{} 分钟前", elapsed / 60),
        3_600..86_400 => format!("{} 小时前", elapsed / 3_600),
        86_400..2_592_000 => format!("{} 天前", elapsed / 86_400),
        _ => {
            let (year, month, day) = civil_from_days(timestamp.div_euclid(86_400));
            format!("{year}-{month:02}-{day:02}")
        }
    }
}

pub fn relative_github_time(value: &str) -> String {
    parse_github_time(value).map_or_else(String::new, relative_time)
}

/// 毫秒时长。
pub fn duration(millis: i64) -> String {
    let seconds = millis.max(0) / 1_000;
    match seconds {
        0..60 => format!("{seconds} 秒"),
        60..3_600 => format!("{} 分 {} 秒", seconds / 60, seconds % 60),
        _ => format!("{} 小时 {} 分", seconds / 3_600, seconds / 60 % 60),
    }
}

pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

/// `query` 在 `text` 里出现的位置(字节)。查找内容全小写时不区分大小写。
pub fn occurrences(text: &str, query: &str) -> Vec<Range<usize>> {
    let ignore_case = !query.chars().any(char::is_uppercase);
    let same = |a: char, b: char| a == b || ignore_case && a.to_lowercase().eq(b.to_lowercase());
    let mut found = Vec::new();
    let mut from = 0;
    while !query.is_empty() && from < text.len() {
        let mut rest = text[from..].chars();
        if query
            .chars()
            .all(|wanted| rest.next().is_some_and(|own| same(own, wanted)))
        {
            let end = text.len() - rest.as_str().len();
            found.push(from..end);
            from = end;
        } else {
            from += text[from..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occurrences_follow_the_case_rule_and_stay_on_characters() {
        let found = |text: &str, query: &str| {
            occurrences(text, query)
                .into_iter()
                .map(|range| text[range].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(found("同步 Sync sync", "sync"), ["Sync", "sync"]);
        assert_eq!(found("Sync sync", "Sync"), ["Sync"]);
        assert_eq!(found("先同步,再同步", "同步"), ["同步", "同步"]);
        assert_eq!(found("aaa", "aa"), ["aa"]);
        assert!(found("abc", "").is_empty());
    }

    #[test]
    fn github_time_round_trips_through_the_calendar() {
        assert_eq!(parse_github_time("1970-01-01T00:00:00Z"), Some(0));
        let leap = parse_github_time("2024-02-29T12:30:00Z").unwrap();
        assert_eq!(leap, 1_709_209_800);
        assert_eq!(civil_from_days(leap.div_euclid(86_400)), (2024, 2, 29));
        assert_eq!(github_time(leap), "2024-02-29T12:30:00Z");
        assert_eq!(parse_github_time("昨天"), None);
    }

    #[test]
    fn relative_time_falls_back_to_a_date_after_a_month() {
        let now = 1_709_209_800;
        assert_eq!(relative_time_at(now + 5, now), "刚刚");
        assert_eq!(relative_time_at(now - 7_200, now), "2 小时前");
        assert_eq!(relative_time_at(now - 40 * 86_400, now), "2024-01-20");
    }
}
