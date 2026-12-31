//! Fechas (`days until 25 dec`, `hace 3 semanas`) y horas del mundo (`time in tokyo`).

use super::calculator::card;
use super::i18n::tr;
use super::units::TO;
use super::Item;
use crate::platform::clock::{self, Moment};

const MONTHS: [(&str, &str); 12] = [
    ("Jan", "january|jan|enero|ene"),
    ("Feb", "february|feb|febrero"),
    ("Mar", "march|mar|marzo"),
    ("Apr", "april|apr|abril|abr"),
    ("May", "may|mayo"),
    ("Jun", "june|jun|junio"),
    ("Jul", "july|jul|julio"),
    ("Aug", "august|aug|agosto|ago"),
    ("Sep", "september|sep|sept|septiembre"),
    ("Oct", "october|oct|octubre"),
    ("Nov", "november|nov|noviembre"),
    ("Dec", "december|dec|diciembre|dic"),
];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Ciudades que se entienden, sin tildes, y la zona de Windows de cada una.
const CITIES: &[(&str, &str)] = &[
    ("utc|gmt", "UTC"),
    ("london|londres|lisbon|lisboa|dublin", "GMT Standard Time"),
    ("canarias|las palmas|tenerife", "GMT Standard Time"),
    ("madrid|barcelona|paris|brussels|bruselas|copenhagen|copenhague", "Romance Standard Time"),
    ("berlin|rome|roma|amsterdam|vienna|viena|stockholm|estocolmo|zurich", "W. Europe Standard Time"),
    ("warsaw|varsovia", "Central European Standard Time"),
    ("athens|atenas|bucharest|bucarest", "GTB Standard Time"),
    ("helsinki|kyiv|kiev", "FLE Standard Time"),
    ("istanbul|estambul", "Turkey Standard Time"),
    ("moscow|moscu", "Russian Standard Time"),
    ("cairo|el cairo", "Egypt Standard Time"),
    ("johannesburg|johannesburgo", "South Africa Standard Time"),
    ("lagos", "W. Central Africa Standard Time"),
    ("nairobi", "E. Africa Standard Time"),
    ("dubai|abu dhabi", "Arabian Standard Time"),
    ("delhi|mumbai|bombay|bangalore|india", "India Standard Time"),
    ("bangkok|hanoi|jakarta|yakarta", "SE Asia Standard Time"),
    ("singapore|singapur", "Singapore Standard Time"),
    ("beijing|pekin|shanghai|hong kong|china", "China Standard Time"),
    ("tokyo|tokio|japan|japon", "Tokyo Standard Time"),
    ("seoul|seul", "Korea Standard Time"),
    ("sydney|sidney|melbourne", "AUS Eastern Standard Time"),
    ("auckland", "New Zealand Standard Time"),
    ("new york|nueva york|nyc|miami|boston|toronto|washington", "Eastern Standard Time"),
    ("chicago|dallas|houston", "Central Standard Time"),
    ("denver", "Mountain Standard Time"),
    ("los angeles|san francisco|sf|la|seattle|vancouver", "Pacific Standard Time"),
    ("mexico|mexico city|ciudad de mexico|cdmx", "Central Standard Time (Mexico)"),
    ("bogota|lima|quito", "SA Pacific Standard Time"),
    ("caracas", "Venezuela Standard Time"),
    ("santiago|santiago de chile", "Pacific SA Standard Time"),
    ("buenos aires", "Argentina Standard Time"),
    ("sao paulo|rio de janeiro", "E. South America Standard Time"),
];

/// `text` llega en minúsculas y sin tildes.
pub(super) fn answer(text: &str) -> Option<Item> {
    let now = clock::utc_now();
    let here = clock::local(now, None)?;
    date(text, days(here.year, here.month, here.day)).or_else(|| time(text, now, here))
}

/// Días desde el 1-1-1970 (algoritmo de Howard Hinnant).
fn days(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * i64::from((month + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn civil(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = ((shifted + 2) % 12 + 1) as u32;
    ((year + era * 400 + i64::from(month <= 2)) as i32, month, day)
}

fn shown(day: i64) -> String {
    let (year, month, number) = civil(day);
    let weekday = tr(WEEKDAYS[(day + 3).rem_euclid(7) as usize]);
    format!("{weekday}, {number} {} {year}", tr(MONTHS[month as usize - 1].0))
}

fn dated(text: &str, day: i64) -> Item {
    let (year, month, number) = civil(day);
    card(text.into(), shown(day), format!("{year:04}-{month:02}-{number:02}"))
}

/// Suma meses sin salirse del mes: 31 de enero + 1 mes es el último de febrero.
fn add_months(day: i64, months: i64) -> Option<i64> {
    let (year, month, number) = civil(day);
    let total = i64::from(year) * 12 + i64::from(month) - 1 + months;
    let (year, month) = (i32::try_from(total.div_euclid(12)).ok()?, total.rem_euclid(12) as u32 + 1);
    let first = days(year, month, 1);
    let next = if month == 12 { days(year + 1, 1, 1) } else { days(year, month + 1, 1) };
    Some(first + i64::from(number).min(next - first) - 1)
}

/// `3 weeks`, `2 dias`: desde `day`, hacia delante o hacia atrás.
fn shift(day: i64, text: &str, sign: i64) -> Option<i64> {
    let (count, unit) = text.split_once(' ')?;
    let count = count.parse::<i64>().ok().filter(|n| (0..=100_000).contains(n))? * sign;
    match unit {
        "day" | "days" | "dia" | "dias" => Some(day + count),
        "week" | "weeks" | "semana" | "semanas" => Some(day + 7 * count),
        "month" | "months" | "mes" | "meses" => add_months(day, count),
        "year" | "years" | "año" | "años" => add_months(day, 12 * count),
        _ => None,
    }
}

fn word(text: &str, today: i64) -> Option<i64> {
    match text {
        "today" | "hoy" => Some(today),
        "tomorrow" | "mañana" => Some(today + 1),
        "yesterday" | "ayer" => Some(today - 1),
        _ => None,
    }
}

/// `25 dec`, `dec 25`, `25 de diciembre 2027` o `2027-12-25`. Sin año, `None` en él.
fn parse_day(text: &str) -> Option<(Option<i32>, u32, u32)> {
    let month_of = |name: &str| MONTHS.iter().position(|(_, names)| names.split('|').any(|n| n == name)).map(|n| n as u32 + 1);
    let parts: Vec<&str> = text.split([' ', '-']).filter(|p| *p != "de" && *p != "del").collect();
    let (year, month, day) = match parts[..] {
        [y, m, d] if y.len() == 4 && m.parse::<u32>().is_ok() => (Some(y.parse().ok()?), m.parse().ok()?, d.parse().ok()?),
        [a, b] => (None, month_of(a).or_else(|| month_of(b))?, a.parse().or_else(|_| b.parse()).ok()?),
        [a, b, y] => (Some(y.parse().ok()?), month_of(a).or_else(|| month_of(b))?, a.parse().or_else(|_| b.parse()).ok()?),
        _ => return None,
    };
    let valid = (1..=12).contains(&month) && civil(days(year.unwrap_or(2000), month, day)).2 == day && day >= 1;
    (valid && year.is_none_or(|y| (1..=9999).contains(&y))).then_some((year, month, day))
}

/// Sin año, la próxima vez que caiga (`forward`) o la última.
fn resolve(text: &str, today: i64, forward: bool) -> Option<i64> {
    if let Some(day) = word(text, today) {
        return Some(day);
    }
    let (year, month, day) = parse_day(text)?;
    if let Some(year) = year {
        return Some(days(year, month, day));
    }
    let this = civil(today).0;
    let at = days(this, month, day);
    Some(match forward {
        true if at < today => days(this + 1, month, day),
        false if at > today => days(this - 1, month, day),
        _ => at,
    })
}

fn date(text: &str, today: i64) -> Option<Item> {
    for (prefixes, forward) in [(["days until ", "dias hasta "], true), (["days since ", "dias desde "], false)] {
        if let Some(rest) = prefixes.iter().find_map(|p| text.strip_prefix(p)) {
            let day = resolve(rest, today, forward)?;
            let count = (day - today).abs();
            let unit = if count == 1 { tr("day") } else { tr("days") };
            return Some(card(shown(day), format!("{count} {unit}"), count.to_string()));
        }
    }
    if let Some(rest) = text.strip_suffix(" ago").or_else(|| text.strip_prefix("hace ")) {
        return Some(dated(text, shift(today, rest, -1)?));
    }
    if let Some(rest) = ["in ", "en ", "dentro de "].iter().find_map(|p| text.strip_prefix(p)) {
        return Some(dated(text, shift(today, rest, 1)?));
    }
    let (start, sign, rest) = text.split_once(" + ").map(|(a, b)| (a, 1, b)).or_else(|| text.split_once(" - ").map(|(a, b)| (a, -1, b)))?;
    Some(dated(text, shift(resolve(start, today, true)?, rest, sign)?))
}

fn city(name: &str) -> Option<&'static str> {
    CITIES.iter().find(|(names, _)| names.split('|').any(|n| n == name)).map(|(_, zone)| *zone)
}

/// `5pm`, `5:30 pm`, `17:00` o `17h`: hora y minuto, y lo que queda detrás.
fn clock_time(text: &str) -> Option<(u32, u32, &str)> {
    let digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (hour, mut rest) = text.split_at(digits(text));
    let mut hour: u32 = hour.parse().ok()?;
    let (mut minute, mut marked) = (0, false);
    if let Some(after) = rest.strip_prefix(':') {
        let (m, after) = after.split_at(digits(after));
        minute = m.parse().ok().filter(|_| m.len() == 2)?;
        (rest, marked) = (after, true);
    }
    let trimmed = rest.trim_start();
    if let Some((pm, after)) = trimmed.strip_prefix("am").map(|r| (false, r)).or_else(|| trimmed.strip_prefix("pm").map(|r| (true, r))) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if pm { 12 } else { 0 };
        (rest, marked) = (after, true);
    } else if let Some(after) = rest.strip_prefix('h') {
        (rest, marked) = (after, true);
    }
    // Un número suelto no es una hora.
    (marked && hour < 24 && minute < 60 && rest.starts_with(' ')).then(|| (hour, minute, rest.trim_start()))
}

fn hour_of(at: Moment) -> String {
    format!("{:02}:{:02}", at.hour, at.minute)
}

fn time(text: &str, now: Moment, here: Moment) -> Option<Item> {
    if let Some(name) = ["time in ", "hora en "].iter().find_map(|p| text.strip_prefix(p)) {
        let there = clock::local(now, Some(city(name)?))?;
        let day = shown(days(there.year, there.month, there.day));
        return Some(card(format!("{name} · {day}"), hour_of(there), hour_of(there)));
    }
    let (hour, minute, rest) = clock_time(text)?;
    // `5pm london in madrid`, o `5pm in tokyo` desde la hora de aquí.
    let (from, to) = match TO.iter().find_map(|to| rest.split_once(to)) {
        Some((from, to)) => (Some(city(from)?), city(to)?),
        None => (None, city(TO.iter().find_map(|to| rest.strip_prefix(&to[1..]))?)?),
    };
    // El día es el de hoy allí de donde se parte.
    let base = match from { Some(zone) => clock::local(now, Some(zone))?, None => here };
    let start = Moment { hour, minute, ..base };
    let there = clock::local(clock::utc(start, from)?, Some(to))?;
    let offset = days(there.year, there.month, there.day) - days(start.year, start.month, start.day);
    let mark = if offset == 0 { String::new() } else { format!(" ({offset:+} {})", tr("day")) };
    Some(card(text.into(), format!("{}{mark}", hour_of(there)), hour_of(there)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calcula_fechas() {
        // Jueves 31-12-2026.
        let today = days(2026, 12, 31);
        for (text, expected) in [
            ("days until 25 dec", "359 days"),
            ("dias hasta 1 de enero", "1 day"),
            ("days since 25 dec", "6 days"),
            ("35 days ago", "Thu, 26 Nov 2026"),
            ("hace 1 semana", "Thu, 24 Dec 2026"),
            ("en 3 semanas", "Thu, 21 Jan 2027"),
            ("today + 2 months", "Sun, 28 Feb 2027"),
            ("2027-03-01 - 1 day", "Sun, 28 Feb 2027"),
            ("mañana + 1 year", "Sat, 1 Jan 2028"),
        ] {
            assert_eq!(date(text, today).map(|i| i.title).as_deref(), Some(expected), "{text}");
        }
        for text in ["days until 31 feb", "days until soon", "in 3 cups", "today", "hoy + x days", "en 999999999 dias"] {
            assert!(date(text, today).is_none(), "{text}");
        }
        for day in [days(1970, 1, 1), days(2024, 2, 29), days(2026, 12, 31)] {
            let (y, m, d) = civil(day);
            assert_eq!(days(y, m, d), day);
        }
    }

    #[test]
    fn pasa_horas_entre_ciudades() {
        let now = Moment { year: 2026, month: 1, day: 15, hour: 12, minute: 0 };
        let title = |text| time(text, now, now).map(|i| i.title);
        assert_eq!(title("time in tokyo").as_deref(), Some("21:00"));
        assert_eq!(title("5pm london in madrid").as_deref(), Some("18:00"));
        assert_eq!(title("17:30 madrid a nueva york").as_deref(), Some("11:30"));
        assert_eq!(title("11pm london to tokyo").as_deref(), Some("08:00 (+1 day)"));
        for text in ["time in mordor", "5 london in madrid", "25:00 london in madrid", "5pm london", "13pm madrid in tokyo"] {
            assert_eq!(title(text), None, "{text}");
        }
        // Todas las zonas de la lista las conoce Windows.
        for (names, zone) in CITIES {
            assert!(clock::local(now, Some(zone)).is_some(), "{names}: {zone}");
        }
    }
}
