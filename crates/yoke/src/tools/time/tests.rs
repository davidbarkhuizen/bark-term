use serde_json::{Map, Value};

use super::*;

/// 30 December 2026, 12:22:27 in Johannesburg.
fn at(zone: Option<&str>, name: &str, arguments: Value) -> Result<String, String> {
    let clock = Clock {
        now: "2026-12-30T10:22:27Z".parse().unwrap(),
        zone: zone.map(|name| TimeZone::get(name).unwrap()),
    };
    let Value::Object(arguments) = arguments else {
        panic!("no object")
    };
    let arguments: Map<_, _> = arguments;
    clock.run(name, &Arguments(arguments))
}

#[track_caller]
fn good(name: &str, arguments: Value) -> String {
    at(Some("Africa/Johannesburg"), name, arguments).unwrap()
}

#[track_caller]
fn bad(name: &str, arguments: Value) -> String {
    at(Some("Africa/Johannesburg"), name, arguments).unwrap_err()
}

#[test]
fn the_current_time_says_where() {
    let here = "in Africa/Johannesburg";
    assert_eq!(
        good("get_current_date", json!({})),
        format!("2026-12-30, Wednesday, {here}")
    );
    assert_eq!(
        good("get_current_time", json!({})),
        format!("12:22:27, UTC+02:00, {here}")
    );
    assert_eq!(
        good("get_current_datetime", json!({})),
        format!("2026-12-30T12:22:27+02:00, Wednesday, {here}")
    );
    // Both sides of the date line.
    let date = |zone| good("get_current_date", json!({ "time_zone": zone }));
    assert_eq!(
        date("Pacific/Kiritimati"),
        "2026-12-31, Thursday, in Pacific/Kiritimati"
    );
    assert_eq!(
        date("Pacific/Pago_Pago"),
        "2026-12-29, Tuesday, in Pacific/Pago_Pago"
    );
    assert_eq!(
        good(
            "get_current_time",
            json!({ "time_zone": "America/St_Johns" })
        ),
        "06:52:27, UTC-03:30, in America/St_Johns"
    );
    assert_eq!(
        bad("get_current_date", json!({ "time_zone": "Europe/Londn" })),
        "there is no time zone Europe/Londn"
    );
}

#[test]
fn without_a_zone_only_named_ones_work() {
    let unknown = at(None, "get_current_date", json!({}));
    assert_eq!(
        unknown.unwrap_err(),
        "the computer's time zone is not known"
    );
    let named = at(None, "get_current_date", json!({ "time_zone": "UTC" }));
    assert_eq!(named.unwrap(), "2026-12-30, Wednesday, in UTC");
    let mixed = json!({ "from": "2026-12-30T10:00Z", "to": "2027-01-01" });
    let mixed = at(None, "time_span", mixed);
    assert_eq!(mixed.unwrap_err(), "give both times an offset, or neither");
}

#[test]
fn dates_are_added_to() {
    let add = |arguments| good("add_to_date", arguments);
    let day = |date: &str, months: i32, days: i32| {
        add(json!({ "date": date, "months": months, "days": days }))
    };
    assert_eq!(day("2026-12-30", 0, 60), "2027-02-28, Sunday");
    // Months first, then days, also with different signs.
    assert_eq!(
        day("2027-01-31", 1, -1),
        "2027-02-27, Saturday (February has no 31st)"
    );
    assert_eq!(
        day("2027-01-31", 1, 0),
        "2027-02-28, Sunday (February has no 31st)"
    );
    assert_eq!(
        day("2028-01-30", 1, 0),
        "2028-02-29, Tuesday (February has no 30th)"
    );
    assert_eq!(day("2028-02-29", 0, 1), "2028-03-01, Wednesday");
    let year = json!({ "date": "2028-02-29", "years": 1, "months": -12 });
    assert_eq!(add(year), "2028-02-29, Tuesday");
    let year = json!({ "date": "2028-02-29", "years": "1" });
    assert_eq!(add(year), "2029-02-28, Wednesday (February has no 29th)");
    let weeks = json!({ "date": "2026-12-30", "weeks": -1, "days": 7 });
    assert_eq!(add(weeks), "2026-12-30, Wednesday");
    let time = json!({ "date": "2026-12-30 23:30", "hours": 1, "minutes": -15 });
    assert_eq!(add(time), "2026-12-31T00:15:00, Thursday");
    let summer = json!({ "date": "2026-12-30T12:22:27+02:00", "months": 6 });
    assert_eq!(
        add(summer),
        "2027-06-30T12:22:27+02:00, Wednesday (offset kept)"
    );
    let utc = json!({ "date": "2026-12-30T12:22Z", "days": 1 });
    assert_eq!(add(utc), "2026-12-31T12:22:00+00:00, Thursday");
}

#[test]
fn what_cannot_be_added_is_explained() {
    let add = |arguments| bad("add_to_date", arguments);
    assert_eq!(
        add(json!({ "date": "2026-12-30", "hours": 1 })),
        "hours need a date with a time"
    );
    assert_eq!(
        add(json!({ "date": "2026-12-30", "days": 1.5 })),
        "days must be a whole number, not 1.5"
    );
    assert!(add(json!({ "date": "2026-12-30" })).starts_with("say how much to add"));
    let only = "only the years 1 to 9999";
    for (date, days) in [("9999-12-31", 1), ("0001-01-01", -1)] {
        assert_eq!(add(json!({ "date": date, "days": days })), only);
    }
    for name in PARTS {
        for much in [9e9, -9e9] {
            let mut arguments = json!({ "date": "2026-12-30T00:00" });
            arguments[name] = json!(much);
            // Minutes are the only unit in which that is no more than the years there are.
            if name != "minutes" {
                assert_eq!(add(arguments), only);
            }
        }
    }
}

#[test]
fn only_clear_dates_are_taken() {
    let day = |date: &str| at(None, "get_day_of_week", json!({ "date": date }));
    for date in [
        "2026-12-30",
        " 2026-12-30 ",
        "2026-12-30T23:59",
        "2026-12-30 23:59:59.123456-11:00",
        "2026-12-30T00:00Z",
    ] {
        assert_eq!(day(date).unwrap(), "Wednesday", "{date}");
    }
    for date in [
        "30/12/2026",
        "03/04",
        "20261230",
        "2026-12-3",
        "2026-13-01",
        "2027-02-29",
        "0000-01-01",
        "-2026-12-30",
        "2026-12-30T",
        "2026-12-30T12",
        "2026-12-30T24:00",
        "2026-12-30T12:22:60",
        "2026-12-30T12:22:05.",
        "2026-12-30T12:22:05.1234567",
        "2026-12-30T12:22+2",
        "2026-12-30T12:22+02:60",
        "2026-12-30T12:22+02:00[Africa/Johannesburg]",
        "2026-12-30+02:00",
        "tomorrow",
        "２026-12-30",
    ] {
        let error = day(date).unwrap_err();
        let form = "date must be like 2026-12-30 or 2026-12-30T12:22, not ";
        assert_eq!(error, format!("{form}{date}"));
    }
    assert_eq!(day("").unwrap_err(), "date is missing");
}

fn span(from: &str, to: &str, unit: &str) -> String {
    good("time_span", json!({ "from": from, "to": to, "unit": unit }))
}

#[test]
fn spans_between_dates_are_whole_days() {
    let dates = ", from 2026-12-30, Wednesday, to 2027-02-28, Sunday";
    assert_eq!(
        span("2026-12-30", "2027-02-28", ""),
        format!("60 days{dates}")
    );
    assert_eq!(
        span("2026-12-30", "2027-02-28", "hours"),
        format!("1440 hours{dates}")
    );
    assert!(span("2026-12-31", "2026-12-30", "").starts_with("minus 1 day, from"));
    assert!(span("2026-12-30", "2026-12-30", "").starts_with("0 days, from"));
    let most = span("0001-01-01", "9999-12-31", "microseconds");
    assert!(most.starts_with("315537811200000000 microseconds"));
}

#[test]
fn spans_between_times_are_what_passed() {
    let start = "2026-12-30T00:00";
    let end = "2027-01-01T03:05:07.25";
    assert_eq!(
        span(start, end, ""),
        "2 days 3 hours 5 minutes 7.25 seconds"
    );
    assert_eq!(
        span(end, start, ""),
        "minus 2 days 3 hours 5 minutes 7.25 seconds"
    );
    assert_eq!(span(start, end, "days"), "about 2.128556134 days");
    assert_eq!(span(start, end, "milliseconds"), "183907250 milliseconds");
    assert_eq!(span(start, start, ""), "0 seconds");
    assert_eq!(
        span(start, "2026-12-30T00:00:00.000001", "days"),
        "less than 0.000000001 days"
    );
    assert_eq!(
        bad(
            "time_span",
            json!({ "from": start, "to": end, "unit": "months" })
        ),
        "unit must be one of: days, hours, minutes, seconds, milliseconds, microseconds"
    );
}

#[test]
fn spans_look_at_offsets() {
    assert_eq!(
        span("2026-12-30T12:00+02:00", "2026-12-30T12:00-05:00", ""),
        "7 hours"
    );
    assert_eq!(
        span("2026-12-30T12:22:27+02:00", "2027-01-01", ""),
        "1 day 11 hours 37 minutes 33 seconds (2027-01-01 is taken in Africa/Johannesburg, \
         +02:00; 2027-01-01 counts from midnight)"
    );
    assert_eq!(
        span("2026-12-30", "2026-12-30T06:00", ""),
        "6 hours (2026-12-30 counts from midnight)"
    );
    // The offset is that of the day, before and after summer time begins and ends.
    let london = |from: &str, to: &str| {
        let arguments = json!({ "from": from, "to": to, "unit": "hours" });
        at(Some("Europe/London"), "time_span", arguments).unwrap()
    };
    let spring = london("2027-03-27T12:00Z", "2027-03-28T12:00");
    assert_eq!(
        spring,
        "23 hours (2027-03-28T12:00 is taken in Europe/London, +01:00)"
    );
    let autumn = london("2027-10-30T12:00+01:00", "2027-10-31T12:00");
    assert_eq!(
        autumn,
        "25 hours (2027-10-31T12:00 is taken in Europe/London, +00:00)"
    );
}
