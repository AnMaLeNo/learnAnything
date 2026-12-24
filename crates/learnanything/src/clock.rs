//! L'heure et les mois, dans le fuseau de la machine (`TZ`).

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

use crate::api::Instant;

/// Vingt-quatre heures.
pub const DAY: Instant = 24 * 60 * 60 * 1000;

pub fn now() -> Instant {
    Timestamp::now().as_millisecond()
}

fn local(at: Instant) -> ZonedDateTime {
    Timestamp::from_millisecond(at).unwrap_or_default().to_zoned_datetime(TimeZone::system())
}

/// Le mois d'un instant : `2026-12`.
pub fn month(at: Instant) -> String {
    local(at).strftime("%Y-%m").to_string()
}

/// Le premier jour du mois suivant : c'est là que les limites repartent de zéro.
pub fn renewal(at: Instant) -> Date {
    let today = local(at).date();
    today.first_of_month().saturating_add(1.month())
}

/// Le premier jour du mois, en toutes lettres : « 1er janvier ».
pub fn renewal_day(at: Instant) -> String {
    const MONTHS: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    format!("1er {}", MONTHS[usize::from(renewal(at).month().unsigned_abs()) - 1])
}

/// Le début et la fin d'un mois écrit `2026-12` ; `None` si ce n'en est pas un.
pub fn bounds(month: &str) -> Option<(Instant, Instant)> {
    let first: Date = format!("{month}-01").parse().ok()?;
    let start = |day: Date| Some(day.to_zoned_datetime(TimeZone::system()).ok()?.timestamp().as_millisecond());
    Some((start(first)?, start(first.saturating_add(1.month()))?))
}

/// Une heure à venir, telle qu'on la dit : « à 21 h 20 », « demain à 9 h », « le 13 décembre ».
pub fn soon(at: Instant, now: Instant) -> String {
    let (then, today) = (local(at), local(now).date());
    let hour = match (then.hour(), then.minute()) {
        (hour, 0) => format!("{hour} h"),
        (hour, minute) => format!("{hour} h {minute:02}"),
    };
    let tomorrow = today.saturating_add(1.day());
    match then.date() {
        day if day == today => format!("à {hour}"),
        day if day == tomorrow => format!("demain à {hour}"),
        _ => format!("le {}", then.strftime("%-d/%m")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(written: &str) -> Instant {
        let civil: jiff::civil::DateTime = written.parse().unwrap();
        civil.to_zoned_datetime(TimeZone::system()).unwrap().timestamp().as_millisecond()
    }

    #[test]
    fn les_limites_repartent_le_premier_du_mois_suivant() {
        let christmas = at("2026-12-24T23:59:59");
        assert_eq!(month(christmas), "2026-12");
        assert_eq!(renewal(christmas).to_string(), "2027-01-01");
        assert_eq!(renewal_day(christmas), "1er janvier");
        assert_eq!(month(at("2027-01-01T00:00:00")), "2027-01");
    }

    #[test]
    fn un_mois_a_un_debut_et_une_fin() {
        assert_eq!(bounds("2026-12"), Some((at("2026-12-01T00:00:00"), at("2027-01-01T00:00:00"))));
        assert_eq!((bounds("2026-13"), bounds("hier")), (None, None));
    }

    #[test]
    fn une_heure_a_venir_se_dit_simplement() {
        let evening = at("2026-12-24T20:00:00");
        assert_eq!(soon(at("2026-12-24T21:20:00"), evening), "à 21 h 20");
        assert_eq!(soon(at("2026-12-25T09:00:00"), evening), "demain à 9 h");
        assert_eq!(soon(at("2026-12-31T02:00:00"), evening), "le 31/12");
    }
}
