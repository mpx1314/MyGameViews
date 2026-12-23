//! Human readable durations and play-date labels.

use chrono::{DateTime, Datelike, Local, TimeZone};

/// Total playtime, rounded down to minutes for display.
pub fn playtime(seconds: u64) -> String {
    let minutes = seconds / 60;
    let hours = minutes / 60;
    let mins = minutes % 60;
    if hours > 0 {
        format!("{hours} 小时 {mins} 分")
    } else if minutes > 0 {
        format!("{minutes} 分")
    } else if seconds > 0 {
        "不足 1 分".to_string()
    } else {
        "0 分".to_string()
    }
}

/// Short session length, e.g. "3 分 20 秒".
pub fn session_length(seconds: u64) -> String {
    if seconds >= 3600 {
        return playtime(seconds);
    }
    let mins = seconds / 60;
    let secs = seconds % 60;
    if mins > 0 {
        format!("{mins} 分 {secs} 秒")
    } else {
        format!("{secs} 秒")
    }
}

/// "上次游玩" value. `now_unix` is passed explicitly so the logic is testable.
pub fn last_played(last_unix: Option<i64>, now_unix: i64) -> String {
    // 0 (or a negative value) is how records encode "never played".
    let Some(last) = last_unix.filter(|last| *last > 0) else {
        return "未游玩".to_string();
    };
    let Some(last_dt) = Local.timestamp_opt(last, 0).single() else {
        return "未游玩".to_string();
    };
    let Some(now_dt) = Local.timestamp_opt(now_unix, 0).single() else {
        return "未游玩".to_string();
    };
    let days = (now_dt.date_naive() - last_dt.date_naive()).num_days();
    match days {
        0 => "今天".to_string(),
        1 => "昨天".to_string(),
        d if d > 1 && d < 7 => format!("{d} 天前"),
        d if d < 0 => "今天".to_string(),
        _ => format!(
            "{}-{:02}-{:02}",
            last_dt.year(),
            last_dt.month(),
            last_dt.day()
        ),
    }
}

/// Local clock label used in toasts.
pub fn clock_label(unix: i64) -> String {
    DateTime::<Local>::from(
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(unix.max(0) as u64),
    )
    .format("%H:%M")
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_playtime_by_minutes() {
        assert_eq!(playtime(0), "0 分");
        assert_eq!(playtime(30), "不足 1 分");
        assert_eq!(playtime(60), "1 分");
        assert_eq!(playtime(59 * 60), "59 分");
        assert_eq!(playtime(60 * 60), "1 小时 0 分");
        assert_eq!(playtime(12 * 3600 + 34 * 60 + 59), "12 小时 34 分");
    }

    #[test]
    fn formats_session_length() {
        assert_eq!(session_length(5), "5 秒");
        assert_eq!(session_length(200), "3 分 20 秒");
        assert_eq!(session_length(3700), "1 小时 1 分");
    }

    #[test]
    fn never_played_is_explicit() {
        assert_eq!(last_played(None, 1_700_000_000), "未游玩");
        assert_eq!(last_played(Some(0), 1_700_000_000), "未游玩");
        assert_eq!(last_played(Some(-5), 1_700_000_000), "未游玩");
    }

    #[test]
    fn yesterday_and_today() {
        let now = Local
            .with_ymd_and_hms(2026, 5, 20, 12, 0, 0)
            .single()
            .unwrap()
            .timestamp();
        let today = Local
            .with_ymd_and_hms(2026, 5, 20, 8, 30, 0)
            .single()
            .unwrap()
            .timestamp();
        let yesterday = Local
            .with_ymd_and_hms(2026, 5, 19, 22, 0, 0)
            .single()
            .unwrap()
            .timestamp();
        assert_eq!(last_played(Some(today), now), "今天");
        assert_eq!(last_played(Some(yesterday), now), "昨天");
    }
}