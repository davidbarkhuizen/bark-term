//! The toolbox for dates and times.

use jiff::civil::{Date, DateTime, Time, Weekday, date};
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Span, Timestamp};
use serde_json::json;
use yoke_llm::Tool;

use super::{Arguments, tool};

/// The units of a time span, with their microseconds.
const UNITS: [(&str, i128); 6] = [
    ("days", 86_400_000_000),
    ("hours", 3_600_000_000),
    ("minutes", 60_000_000),
    ("seconds", 1_000_000),
    ("milliseconds", 1_000),
    ("microseconds", 1),
];

/// What can be added to a date.
pub(super) const PARTS: [&str; 6] = ["years", "months", "weeks", "days", "hours", "minutes"];

const YEARS: &str = "only the years 1 to 9999";

pub(super) fn has(name: &str) -> bool {
    tools().iter().any(|tool| tool.name == name)
}

pub(super) fn tools() -> Vec<Tool> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let zone =
        "Only if another place is meant, such as Europe/London. Leave it out for the user's own";
    let zone = || json!({ "time_zone": text(zone) });
    let moment =
        "Such as 2026-12-30 or 2026-12-30T12:22:05+02:00. The time and offset are optional";
    let number = json!({ "type": "integer" });
    let units: Vec<_> = UNITS.iter().map(|(name, _)| name).collect();
    let unit = json!({
        "type": "string",
        "enum": units,
        "description": "Give the whole span in this unit. Default: split up, such as 2 days 3 hours",
    });
    vec![
        tool(
            "get_current_date",
            "Today's date and day of the week. You do not know them: your training ended long ago. \
             Call this whenever an answer depends on today.",
            zone(),
            &[],
        ),
        tool(
            "get_current_time",
            "The time of day now. You cannot know it without this.",
            zone(),
            &[],
        ),
        tool(
            "get_current_datetime",
            "The date, time, offset and day of the week now. You cannot know them without this.",
            zone(),
            &[],
        ),
        tool(
            "add_to_date",
            "Add to a date, or subtract with negative numbers. Returns the new date and its day \
             of the week. Hours and minutes need a date with a time. To start from today, get \
             today's date first: do not guess it.",
            json!({
                "date": text(moment), "years": number, "months": number, "weeks": number,
                "days": number, "hours": number, "minutes": number,
            }),
            &["date"],
        ),
        tool(
            "time_span",
            "The time between two dates or times. Negative if to is before from. If one of them is \
             today or now, get it from the clock first: do not guess it.",
            json!({ "from": text(moment), "to": text(moment), "unit": unit }),
            &["from", "to"],
        ),
        tool(
            "get_day_of_week",
            "The day of the week of a date.",
            json!({ "date": text(moment) }),
            &["date"],
        ),
    ]
}

/// The present time in UTC, to the minute.
pub fn now() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%MZ").to_string()
}

/// The name of the computer's time zone, if it has one.
pub fn zone_name() -> Option<String> {
    let zone = TimeZone::try_system().ok()?;
    zone.iana_name().map(str::to_owned)
}

/// What the time is, and where.
pub(super) struct Clock {
    now: Timestamp,
    /// None if the computer's zone cannot be found.
    zone: Option<TimeZone>,
}

impl Clock {
    pub(super) fn system() -> Self {
        Self {
            now: Timestamp::now(),
            zone: TimeZone::try_system().ok(),
        }
    }

    pub(super) fn run(&self, name: &str, arguments: &Arguments) -> Result<String, String> {
        match name {
            "add_to_date" => add(arguments),
            "time_span" => self.span(arguments),
            "get_day_of_week" => {
                let moment = Moment::of(arguments, "date")?;
                Ok(day(moment.date.weekday()).to_owned())
            }
            _ => self.current(name, arguments),
        }
    }

    fn current(&self, name: &str, arguments: &Arguments) -> Result<String, String> {
        let zone = match arguments.text("time_zone")?.filter(|name| !name.is_empty()) {
            Some(name) => {
                TimeZone::get(name).map_err(|_| format!("there is no time zone {name}"))?
            }
            None => self
                .zone
                .clone()
                .ok_or("the computer's time zone is not known")?,
        };
        let now = self.now.to_zoned_datetime(zone);
        let offset = offset(now.offset());
        let weekday = day(now.weekday());
        let place = now.time_zone().iana_name();
        let place = |otherwise| place.map_or(otherwise, |name| format!(", in {name}"));
        let time = now.strftime("%H:%M:%S");
        Ok(match name {
            "get_current_date" => {
                format!(
                    "{}, {weekday}{}",
                    now.date(),
                    place(format!(", UTC{offset}"))
                )
            }
            "get_current_time" => format!("{time}, UTC{offset}{}", place(String::new())),
            _ => format!(
                "{}T{time}{offset}, {weekday}{}",
                now.date(),
                place(String::new())
            ),
        })
    }

    fn span(&self, arguments: &Arguments) -> Result<String, String> {
        let from = Moment::of(arguments, "from")?;
        let to = Moment::of(arguments, "to")?;
        let unit = match arguments.text("unit")?.filter(|unit| !unit.is_empty()) {
            None => None,
            Some(wanted) => {
                let names = || UNITS.map(|(name, _)| name).join(", ");
                let unit = UNITS.into_iter().find(|(name, _)| *name == wanted);
                Some(unit.ok_or_else(|| format!("unit must be one of: {}", names()))?)
            }
        };
        let dates = from.time.is_none() && to.time.is_none();
        let mut notes = Vec::new();
        let mut at = |moment: &Moment, other: &Moment| {
            let mut offset = moment.offset;
            if offset.is_none() && other.offset.is_some() {
                let zone = self.zone.clone();
                let zone = zone.ok_or("give both times an offset, or neither")?;
                let name = zone
                    .iana_name()
                    .unwrap_or("the user's time zone")
                    .to_owned();
                let here = zone
                    .to_ambiguous_zoned_datetime(moment.civil())
                    .compatible();
                let here = here.map_err(|_| YEARS)?.offset();
                notes.push(format!(
                    "{} is taken in {name}, {}",
                    moment.text,
                    self::offset(here)
                ));
                offset = Some(here);
            }
            if moment.time.is_none() && !dates {
                notes.push(format!("{} counts from midnight", moment.text));
            }
            Ok::<_, String>(moment.micros(offset))
        };
        let micros = at(&to, &from)? - at(&from, &to)?;
        let unit = unit.or(dates.then_some(UNITS[0]));
        let mut result = match unit {
            Some((name, size)) => in_unit(micros, name, size),
            None => split(micros),
        };
        if dates {
            let shown = |m: &Moment| format!("{}, {}", m.date, day(m.date.weekday()));
            result += &format!(", from {}, to {}", shown(&from), shown(&to));
        }
        if !notes.is_empty() {
            result += &format!(" ({})", notes.join("; "));
        }
        Ok(result)
    }
}

/// A date of the model's, perhaps with a time and an offset.
struct Moment {
    text: String,
    date: Date,
    time: Option<Time>,
    offset: Option<Offset>,
}

impl Moment {
    /// The library would take more, and leave out what it does not need.
    fn of(arguments: &Arguments, name: &str) -> Result<Self, String> {
        let text = arguments.needed(name)?.trim();
        let wrong = || {
            let shown: String = text.chars().take(60).collect();
            format!("{name} must be like 2026-12-30 or 2026-12-30T12:22, not {shown}")
        };
        Self::parts(text).ok_or_else(wrong)
    }

    fn parts(text: &str) -> Option<Self> {
        let mut rest = text;
        let year = digits(&mut rest, 4).filter(|year| *year > 0)?;
        let month = after(&mut rest, '-')?;
        let day = after(&mut rest, '-')?;
        let date = Date::new(year as i16, month as i8, day as i8).ok()?;
        let (mut time, mut offset) = (None, None);
        if let Some(clock) = rest.strip_prefix(['T', ' ']) {
            rest = clock;
            let hour = digits(&mut rest, 2)?;
            let minute = after(&mut rest, ':')?;
            let (mut second, mut nanos) = (0, 0);
            if rest.starts_with(':') {
                second = after(&mut rest, ':')?;
                if let Some(fraction) = rest.strip_prefix('.') {
                    let count = fraction.bytes().take_while(u8::is_ascii_digit).count();
                    rest = fraction;
                    let given = digits(&mut rest, count).filter(|_| (1..=6).contains(&count))?;
                    nanos = given * 10_i32.pow(9 - count as u32);
                }
            }
            time = Some(Time::new(hour as i8, minute as i8, second as i8, nanos).ok()?);
            if let Some(end) = rest.strip_prefix('Z') {
                (rest, offset) = (end, Some(Offset::UTC));
            } else if let Some(end) = rest.strip_prefix(['+', '-']) {
                let sign = if rest.starts_with('-') { -1 } else { 1 };
                rest = end;
                let hours = digits(&mut rest, 2).filter(|hours| *hours < 24)?;
                let minutes = after(&mut rest, ':').filter(|minutes| *minutes < 60)?;
                let seconds = sign * (hours * 3600 + minutes * 60);
                offset = Some(Offset::from_seconds(seconds).ok()?);
            }
        }
        rest.is_empty().then(|| Self {
            text: text.to_owned(),
            date,
            time,
            offset,
        })
    }

    fn civil(&self) -> DateTime {
        self.date.to_datetime(self.time.unwrap_or(Time::midnight()))
    }

    fn micros(&self, offset: Option<Offset>) -> i128 {
        let since = self.civil().duration_since(date(1970, 1, 1).at(0, 0, 0, 0));
        since.as_micros() - i128::from(offset.map_or(0, Offset::seconds)) * 1_000_000
    }
}

/// Takes exactly so many digits from the beginning.
fn digits(rest: &mut &str, count: usize) -> Option<i32> {
    let found = rest.get(..count)?;
    if !found.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    *rest = &rest[count..];
    found.parse().ok()
}

/// Takes a sign and two digits.
fn after(rest: &mut &str, sign: char) -> Option<i32> {
    *rest = rest.strip_prefix(sign)?;
    digits(rest, 2)
}

fn add(arguments: &Arguments) -> Result<String, String> {
    let moment = Moment::of(arguments, "date")?;
    let number = |name| arguments.signed(name);
    let given = PARTS.map(number);
    if given.iter().all(|given| matches!(given, Ok(None))) {
        return Err("say how much to add: years, months, weeks, days, hours or minutes".into());
    }
    let [years, months, weeks, days, hours, minutes] = given;
    let (hours, minutes) = (hours?, minutes?);
    if moment.time.is_none() && (hours.is_some() || minutes.is_some()) {
        let unit = if hours.is_some() { "hours" } else { "minutes" };
        return Err(format!("{unit} need a date with a time"));
    }
    let sum = |large: Option<i64>, size, small: Option<i64>| {
        large.unwrap_or(0) * size + small.unwrap_or(0)
    };
    // In one span, the library gives all parts the same sign.
    let months = Span::new().try_months(sum(years?, 12, months?));
    let start = moment.civil();
    let later = months.and_then(|months| start.checked_add(months));
    let later = later.map_err(|_| YEARS)?;
    let mut notes = Vec::new();
    if later.day() < start.day() {
        let ordinal = if start.day() == 31 { "st" } else { "th" };
        let month = later.strftime("%B");
        notes.push(format!("{month} has no {}{ordinal}", start.day()));
    }
    let minutes = sum(weeks?, 7, days?) * 24 * 60 + sum(hours, 60, minutes);
    let end = later.checked_add(SignedDuration::from_mins(minutes));
    let end = end.ok().filter(|end| (1..=9999).contains(&end.year()));
    let end = end.ok_or(YEARS)?;
    let mut result = end.date().to_string();
    if moment.time.is_some() {
        result += &format!("T{}", end.time());
    }
    if let Some(given) = moment.offset {
        result += &offset(given);
        if given != Offset::UTC {
            notes.push("offset kept".into());
        }
    }
    result += &format!(", {}", day(end.weekday()));
    if !notes.is_empty() {
        result += &format!(" ({})", notes.join("; "));
    }
    Ok(result)
}

fn day(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

fn offset(offset: Offset) -> String {
    let seconds = offset.seconds();
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

fn counted(number: &str, name: &str) -> String {
    let name = if number == "1" {
        name.trim_end_matches('s')
    } else {
        name
    };
    format!("{number} {name}")
}

/// A number with so many decimals, without zeros at the end.
fn decimal(scaled: u128, decimals: usize) -> String {
    let one = 10_u128.pow(decimals as u32);
    let text = format!("{}.{:0decimals$}", scaled / one, scaled % one);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn minus(micros: i128) -> &'static str {
    if micros < 0 { "minus " } else { "" }
}

fn in_unit(micros: i128, name: &str, size: i128) -> String {
    const DECIMALS: usize = 9;
    let (size, scaled) = (size.unsigned_abs(), micros.unsigned_abs() * 1_000_000_000);
    let rounded = (scaled + size / 2) / size;
    if rounded == 0 && micros != 0 {
        return format!("{}less than 0.000000001 {name}", minus(micros));
    }
    let about = if scaled.is_multiple_of(size) {
        ""
    } else {
        "about "
    };
    let number = counted(&decimal(rounded, DECIMALS), name);
    format!("{about}{}{number}", minus(micros))
}

fn split(micros: i128) -> String {
    let mut rest = micros.unsigned_abs();
    let mut parts = Vec::new();
    for (name, size) in &UNITS[..3] {
        let size = size.unsigned_abs();
        if rest >= size {
            parts.push(counted(&(rest / size).to_string(), name));
            rest %= size;
        }
    }
    if rest > 0 || parts.is_empty() {
        parts.push(counted(&decimal(rest, 6), "seconds"));
    }
    format!("{}{}", minus(micros), parts.join(" "))
}

#[cfg(test)]
mod tests;
