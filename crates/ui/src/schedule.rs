use anyhow::{Context, Result, anyhow, ensure};
use chrono::{DateTime, FixedOffset, Local, LocalResult, NaiveDate, NaiveTime, TimeZone};
use quickpost_core::Schedule;

pub fn local(at: &str) -> Option<DateTime<Local>> {
    Some(DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&Local))
}

pub fn label(at: &str) -> String {
    local(at)
        .map(|date| date.format("%a %d %b · %H:%M UTC%:z").to_string())
        .unwrap_or_else(|| at.to_owned())
}

pub fn parse(day: NaiveDate, time: &str, now: DateTime<Local>) -> Result<Schedule> {
    let time = time.trim();
    let offset_start = time
        .char_indices()
        .find_map(|(index, c)| matches!(c, '+' | '-' | 'Z').then_some(index))
        .unwrap_or(time.len());
    let (clock, offset) = time.split_at(offset_start);
    let clock = NaiveTime::parse_from_str(clock, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(clock, "%H:%M:%S"))
        .context("Enter time as HH:MM (24-hour clock)")?;
    let local = day.and_time(clock);
    let at: DateTime<FixedOffset> = if offset.is_empty() {
        match Local.from_local_datetime(&local) {
            LocalResult::Single(at) => at.fixed_offset(),
            LocalResult::Ambiguous(_, _) => {
                return Err(anyhow!(
                    "Time occurs twice. Add its UTC offset (for example 01:30-04:00)."
                ));
            }
            LocalResult::None => return Err(anyhow!("Time does not exist in the local timezone.")),
        }
    } else {
        DateTime::parse_from_rfc3339(&format!("{}{offset}", local.format("%Y-%m-%dT%H:%M:%S")))
            .context("Use a UTC offset like +02:00, -04:00, or Z")?
    };
    ensure!(at > now, "Choose a time in the future.");
    Ok(Schedule {
        at: at.to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_offset_and_seconds_survive() {
        let day = NaiveDate::from_ymd_opt(2040, 4, 12).unwrap();
        let now = Local.timestamp_opt(0, 0).unwrap();
        let value = parse(day, "09:00:42+02:00", now).unwrap();
        assert_eq!(value.at, "2040-04-12T09:00:42+02:00");
    }

    #[test]
    fn rejects_past_and_invalid_times() {
        let day = NaiveDate::from_ymd_opt(1969, 4, 12).unwrap();
        let now = Local.timestamp_opt(0, 0).unwrap();
        assert!(parse(day, "09:00Z", now).is_err());
        let future = NaiveDate::from_ymd_opt(2040, 4, 12).unwrap();
        for clock in ["25:12", "09:00+88:22"] {
            assert!(parse(future, clock, now).is_err());
        }
    }
}
