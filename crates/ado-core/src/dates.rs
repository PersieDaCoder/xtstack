use std::fmt;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(i64);

impl Day {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Day> {
        let made = Day(from_civil(i64::from(year), i64::from(month), i64::from(day)));
        ((1..=12).contains(&month) && (1..=31).contains(&day) && made.civil() == (year, month, day)).then_some(made)
    }

    pub fn from_iso(text: &str) -> Option<Day> {
        let mut parts = text.get(..10)?.split('-');
        let year = parts.next()?;
        if year.len() != 4 {
            return None;
        }
        Day::new(year.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?)
    }

    pub fn plus(self, days: i64) -> Day {
        Day(self.0 + days)
    }

    pub fn civil(self) -> (i32, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let of_era = z.rem_euclid(146_097);
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted = (5 * of_year + 2) / 153;
        let day = of_year - (153 * shifted + 2) / 5 + 1;
        let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        (year as i32, month as u32, day as u32)
    }

    pub fn is_weekend(self) -> bool {
        matches!((self.0 + 4).rem_euclid(7), 0 | 6)
    }

    pub fn work_days_to(self, last: Day) -> usize {
        (self.0..=last.0).filter(|&d| !Day(d).is_weekend()).count()
    }

    pub fn since(self, earlier: Day) -> i64 {
        self.0 - earlier.0
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.civil();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

fn from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * shifted + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

pub fn millis(iso: &str) -> Option<i64> {
    let day = Day::from_iso(iso)?;
    let Some(clock) = iso.get(11..) else { return Some(day.0 * 86_400_000) };
    let part = |from: usize| clock.get(from..from + 2).and_then(|p| p.parse::<i64>().ok());
    let (hour, minute, second) = (part(0)?, part(3)?, part(6).unwrap_or_default());
    let rest = clock.get(8..).unwrap_or_default();
    let digits: String = rest.strip_prefix('.').unwrap_or_default().chars().take_while(char::is_ascii_digit).chain("000".chars()).take(3).collect();
    let mut at = ((day.0 * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + digits.parse::<i64>().unwrap_or_default();
    if let Some(sign) = rest.rfind(['+', '-']) {
        let shift = rest.get(sign + 1..sign + 3)?.parse::<i64>().ok()? * 60 + rest.get(sign + 4..sign + 6).and_then(|m| m.parse::<i64>().ok()).unwrap_or_default();
        at -= if rest.as_bytes()[sign] == b'-' { -shift } else { shift } * 60_000;
    }
    Some(at)
}

pub fn utc(at: SystemTime) -> String {
    let millis = at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    iso(millis)
}

pub fn iso(millis: i64) -> String {
    let (day, rest) = (millis.div_euclid(86_400_000), millis.rem_euclid(86_400_000));
    let seconds = rest / 1000;
    format!("{}T{:02}:{:02}:{:02}.{:03}Z", Day(day), seconds / 3600, seconds / 60 % 60, seconds % 60, rest % 1000)
}

pub fn typed(text: &str, today: Day) -> Option<Day> {
    let text = text.trim().to_lowercase();
    if text == "today" {
        return Some(today);
    }
    if let Some(days) = text.strip_prefix('+') {
        return Some(today.plus(days.parse::<u16>().ok()?.into()));
    }
    if text.len() == 10 && text.contains('-') {
        return Day::from_iso(&text);
    }
    let (year, month, _) = today.civil();
    let mut parts = text.split('/').map(|p| p.parse::<u32>().ok().filter(|_| p.len() <= 2));
    let day = parts.next()??;
    match (parts.next(), parts.next()) {
        (None, _) => {
            let options = (-1..=1).filter_map(|step| {
                let at = year * 12 + month as i32 - 1 + step;
                Day::new(at.div_euclid(12), at.rem_euclid(12) as u32 + 1, day)
            });
            options.min_by_key(|d| d.since(today).abs())
        }
        (Some(month), None) => {
            let month = month?;
            (year - 1..=year + 1).filter_map(|y| Day::new(y, month, day)).min_by_key(|d| d.since(today).abs())
        }
        _ => None,
    }
}
