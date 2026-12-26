//! The calendar (backend `Dissonance.Calendar`, web `lib/calendar.ts`): events that come from
//! date polls, and events made in the calendar itself. When a poll whose options are moments
//! ends, the most voted one goes into the calendar of everyone who voted for it and of its
//! author. An event made in the calendar is in its author's at once, and an invite in the
//! calendar of each person invited (`pending`) until they accept or refuse it. It can invite a
//! whole server too (`invited_server`): each member has it as an invite, with no attendee row
//! until they answer. The rules the
//! screen needs live here (days, phases, what is new), so they are tested without a window.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use serde::Deserialize;

/// After its start, an event shows as "happening now" this long (events have no end).
pub const HAPPENING: Duration = Duration::hours(2);

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Attendee {
    pub id: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    /// Took it out of their calendar ("não vou mais"), or refused the invite.
    pub declined: bool,
    pub declined_at: Option<String>,
    /// Invited and not answered yet.
    pub pending: bool,
}

/// Someone I can invite to an event (`GET /api/calendar/people`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Person {
    pub id: String,
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub avatar_url: Option<String>,
    /// A friend (else someone from a server we share).
    pub friend: bool,
}

impl Person {
    pub fn name(&self) -> String {
        self.display_name.clone().or_else(|| self.username.clone()).unwrap_or_default()
    }
}

/// A server an event invites whole, or one I can invite whole (`GET /api/calendar/servers`:
/// I own or manage it).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvitedServer {
    pub id: String,
    pub name: String,
    pub icon_url: Option<String>,
    /// How many people are in it now (the author included).
    pub members: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarEvent {
    pub id: String,
    /// "poll": a date poll's winner; "own": made in the calendar (no poll, no place).
    pub kind: String,
    /// Empty for an event made in the calendar.
    pub poll_id: String,
    pub option_id: Option<String>,
    /// The poll's question ("Raid de sábado"), or the event's name.
    pub title: String,
    /// The winning option as written ("Sábado, 21/11 às 18:00"); empty for an own event.
    pub option_text: String,
    /// What an own event is about (its author wrote it).
    pub description: Option<String>,
    pub starts_at: String,
    /// "channel", "dm", or "personal" (made in the calendar).
    pub scope: String,
    pub channel_id: String,
    pub server_id: Option<String>,
    pub server_name: Option<String>,
    pub channel_name: Option<String>,
    pub author_id: String,
    pub author_name: Option<String>,
    pub attendees: Vec<Attendee>,
    /// Everyone in this server is invited; a member without an attendee row hasn't answered.
    pub invited_server: Option<InvitedServer>,
    /// Only as it arrives: I silenced that server's events, so nothing is said about it.
    pub quiet: bool,
    pub inserted_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Upcoming,
    Now,
    Past,
}

impl CalendarEvent {
    pub fn starts(&self) -> Option<DateTime<Utc>> {
        parse(&self.starts_at)
    }

    /// The day it falls on here.
    pub fn day(&self) -> Option<NaiveDate> {
        self.starts().map(|at| at.with_timezone(&Local).date_naive())
    }

    pub fn phase(&self, now: DateTime<Utc>) -> Phase {
        match self.starts() {
            Some(at) if now < at => Phase::Upcoming,
            Some(at) if now < at + HAPPENING => Phase::Now,
            _ => Phase::Past,
        }
    }

    /// The people going (not those who took it out, nor those who haven't answered an invite).
    pub fn going(&self) -> impl Iterator<Item = &Attendee> {
        self.attendees.iter().filter(|a| !a.declined && !a.pending)
    }

    /// Invited and not answered yet.
    pub fn awaiting(&self) -> impl Iterator<Item = &Attendee> {
        self.attendees.iter().filter(|a| !a.declined && a.pending)
    }

    /// Made in the calendar (not from a poll): nothing to open, no place.
    pub fn is_own(&self) -> bool {
        self.kind == "own" || self.poll_id.is_empty()
    }

    /// `me` was invited to it (by name, or with my server) and hasn't answered.
    pub fn invited(&self, me: &str) -> bool {
        if me.is_empty() {
            return false;
        }
        match self.attendees.iter().find(|a| a.id == me) {
            Some(a) => a.pending && !a.declined,
            // With the server: in my calendar only while I'm in it, so no row means no answer yet.
            None => self.invited_server.is_some() && self.author_id != me,
        }
    }

    /// Of the invited server, how many haven't answered: its members less those who did and
    /// the author (never below zero, once people leave it).
    pub fn server_awaiting(&self) -> u32 {
        let Some(server) = &self.invited_server else { return 0 };
        let mut answered: std::collections::HashSet<&str> = self.attendees.iter().filter(|a| !a.pending).map(|a| a.id.as_str()).collect();
        answered.insert(self.author_id.as_str());
        server.members.saturating_sub(answered.len() as u32)
    }

    pub fn declined(&self) -> impl Iterator<Item = &Attendee> {
        self.attendees.iter().filter(|a| a.declined)
    }

    /// "#raid · Gaming Night" for a channel's poll; `None` for a conversation's (the app
    /// names it from its own list).
    pub fn place(&self) -> Option<String> {
        if self.scope != "channel" {
            return None;
        }
        let channel = self.channel_name.as_deref()?;
        Some(match self.server_name.as_deref() {
            Some(server) => format!("#{channel} · {server}"),
            None => format!("#{channel}"),
        })
    }
}

/// An RFC 3339 time from the server (with or without its `Z`).
pub fn parse(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").map(|n| Utc.from_utc_datetime(&n)))
        .ok()
}

/// Soonest first.
pub fn sorted(events: impl IntoIterator<Item = CalendarEvent>) -> Vec<CalendarEvent> {
    let mut list: Vec<CalendarEvent> = events.into_iter().collect();
    list.sort_by(|a, b| a.starts_at.cmp(&b.starts_at).then(a.id.cmp(&b.id)));
    list
}

/// The next event still to come (or happening now).
pub fn next(events: &[CalendarEvent], now: DateTime<Utc>) -> Option<&CalendarEvent> {
    events.iter().filter(|e| e.phase(now) != Phase::Past).min_by(|a, b| a.starts_at.cmp(&b.starts_at))
}

/// The 42 days (6 weeks) shown for a month, from the first week's start (0 = Sunday).
pub fn month_grid(year: i32, month: u32, first_weekday: u32) -> Vec<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default();
    let offset = (first.weekday().num_days_from_sunday() + 7 - first_weekday) % 7;
    let start = first - Duration::days(offset as i64);
    (0..42).map(|i| start + Duration::days(i)).collect()
}

/// When a new event starts if made from a day picked in the month (web `defaultStart`): that day
/// at 20:00, or (today, past 20:00) the next round hour; an hour ahead when no day is picked.
/// Local times.
pub fn default_start(day: Option<NaiveDate>, now: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    use chrono::Timelike;
    let next_hour = now + Duration::hours(1);
    let soon = next_hour.with_minute(0).and_then(|t| t.with_second(0)).and_then(|t| t.with_nanosecond(0)).unwrap_or(next_hour);
    let Some(day) = day else { return soon };
    let at = day.and_hms_opt(20, 0, 0).unwrap_or(soon);
    if at > now || soon.date() != day {
        at
    } else {
        soon
    }
}

/// The language's first day of the week: Monday in most of Europe, Sunday elsewhere.
pub fn first_weekday(language: &str) -> u32 {
    if ["de", "es", "ru"].contains(&language) {
        1
    } else {
        0
    }
}

/// What is new since I last opened the calendar: events that came in (not mine), and people
/// who took my events out. Drives the badge on the calendar's key.
pub fn news_count(events: &[CalendarEvent], me: &str, last_seen: Option<DateTime<Utc>>) -> usize {
    if me.is_empty() {
        return 0;
    }
    let after = |s: &str| parse(s).is_some_and(|at| last_seen.is_none_or(|seen| at > seen));
    events
        .iter()
        .map(|e| {
            if e.author_id == me {
                e.declined().filter(|a| a.declined_at.as_deref().is_some_and(after)).count()
            } else {
                usize::from(after(&e.inserted_at))
            }
        })
        .sum()
}

/// How far a moment is, in the words the screen uses (keys of `calendar.rel.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relative {
    Minutes(i64),
    Hours(i64),
    Tomorrow,
    Days(i64),
    DaysAgo(i64),
    /// A week away or more ("in 2 weeks"), rounded.
    Weeks(i64),
    WeeksAgo(i64),
    /// Today, a while ago (but no longer happening).
    EarlierToday,
}

/// "in 12 min", "in 3 h", "tomorrow", "in 4 days", "2 days ago"; `None` while it happens.
pub fn relative(starts: DateTime<Utc>, now: DateTime<Utc>) -> Option<Relative> {
    let diff = starts - now;
    if diff <= Duration::zero() && -diff < HAPPENING {
        return None;
    }
    if diff > Duration::zero() {
        let minutes = (diff.num_seconds() + 59) / 60;
        if minutes < 60 {
            return Some(Relative::Minutes(minutes));
        }
        if diff < Duration::hours(6) {
            return Some(Relative::Hours((minutes + 30) / 60));
        }
    }
    let today = now.with_timezone(&Local).date_naive();
    let day = starts.with_timezone(&Local).date_naive();
    let days = (day - today).num_days();
    Some(match days {
        0 if diff > Duration::zero() => Relative::Hours((diff.num_minutes() + 30) / 60),
        0 => Relative::EarlierToday,
        1 => Relative::Tomorrow,
        d => apart(d),
    })
}

/// How far a day is from today, beside its title in the agenda ("in 3 days", "in 2 weeks");
/// `None` for today and tomorrow (their titles say so).
pub fn day_distance(day: NaiveDate, today: NaiveDate) -> Option<Relative> {
    match (day - today).num_days() {
        0 | 1 => None,
        d => Some(apart(d)),
    }
}

/// Days apart (not today or tomorrow): days within a week, then weeks.
fn apart(days: i64) -> Relative {
    let weeks = (days.abs() as f64 / 7.0).round() as i64;
    match days {
        d if d > 1 && d < 7 => Relative::Days(d),
        d if d >= 7 => Relative::Weeks(weeks),
        d if d > -7 => Relative::DaysAgo(-d),
        _ => Relative::WeeksAgo(weeks),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        parse(s).unwrap()
    }

    fn event(id: &str, starts: &str) -> CalendarEvent {
        CalendarEvent {
            id: id.into(),
            title: "Raid".into(),
            starts_at: starts.into(),
            scope: "channel".into(),
            channel_name: Some("geral".into()),
            server_name: Some("Gaming Night".into()),
            author_id: "ana".into(),
            attendees: vec![
                Attendee { id: "ana".into(), ..Default::default() },
                Attendee { id: "bruno".into(), ..Default::default() },
            ],
            inserted_at: "2026-11-15T10:00:00Z".into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_server_s_shape_is_read() {
        let e: CalendarEvent = serde_json::from_value(serde_json::json!({
            "id": "e1", "pollId": "p1", "optionId": "o1", "title": "Raid", "optionText": "Sábado às 20:00",
            "startsAt": "2026-11-21T23:00:00Z", "scope": "channel", "channelId": "c1", "serverId": "s1",
            "serverName": "Gaming Night", "channelName": "geral", "authorId": "ana", "authorName": "Ana",
            "attendees": [{"id": "ana", "name": "Ana", "avatarUrl": null, "declined": false, "declinedAt": null},
                          {"id": "bruno", "name": "Bruno", "declined": true, "declinedAt": "2026-11-16T10:00:00Z"}],
            "insertedAt": "2026-11-15T10:00:00Z", "updatedAt": "2026-11-15T10:00:00Z"
        }))
        .unwrap();
        assert_eq!(e.going().count(), 1);
        assert_eq!(e.place().as_deref(), Some("#geral · Gaming Night"));
        assert_eq!(e.starts(), Some(at("2026-11-21T23:00:00Z")));
    }

    #[test]
    fn a_member_of_an_invited_server_without_an_answer_is_invited() {
        let e: CalendarEvent = serde_json::from_value(serde_json::json!({
            "id": "e1", "kind": "own", "pollId": "", "title": "Raid", "startsAt": "2026-11-21T23:00:00Z",
            "scope": "personal", "channelId": "", "authorId": "ana", "authorName": "Ana",
            "attendees": [{"id": "ana", "declined": false, "pending": false},
                          {"id": "bruno", "declined": false, "pending": false},
                          {"id": "dani", "declined": false, "pending": true}],
            "invitedServer": {"id": "s1", "name": "Gaming Night", "iconUrl": null, "members": 5},
            "insertedAt": "2026-11-15T10:00:00Z", "updatedAt": "2026-11-15T10:00:00Z"
        }))
        .unwrap();
        assert_eq!(e.invited_server.as_ref().map(|s| s.name.as_str()), Some("Gaming Night"));
        // No row: invited with the server. A row: what it says.
        assert!(e.invited("carla") && e.invited("dani"));
        assert!(!e.invited("bruno") && !e.invited("ana"));
        assert_eq!(e.server_awaiting(), 3);
        assert_eq!(event("p", "2026-11-21T23:00:00Z").server_awaiting(), 0);
    }

    #[test]
    fn an_invite_not_answered_yet_is_not_going() {
        let e: CalendarEvent = serde_json::from_value(serde_json::json!({
            "id": "e1", "kind": "own", "pollId": "", "optionId": null, "title": "Jogatina", "optionText": "",
            "description": "Na Sala de voz", "startsAt": "2026-11-21T23:00:00Z", "scope": "personal", "channelId": "",
            "serverId": null, "serverName": null, "channelName": null, "authorId": "ana", "authorName": "Ana",
            "attendees": [{"id": "ana", "name": "Ana", "declined": false, "pending": false},
                          {"id": "bruno", "name": "Bruno", "declined": false, "pending": true},
                          {"id": "carla", "name": "Carla", "declined": true, "pending": false}],
            "insertedAt": "2026-11-15T10:00:00Z", "updatedAt": "2026-11-15T10:00:00Z"
        }))
        .unwrap();
        assert!(e.is_own());
        let from_poll = CalendarEvent { kind: "poll".into(), poll_id: "p1".into(), ..event("p", "2026-11-21T23:00:00Z") };
        assert!(!from_poll.is_own());
        assert_eq!(e.description.as_deref(), Some("Na Sala de voz"));
        assert_eq!(e.going().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["ana"]);
        assert_eq!(e.awaiting().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["bruno"]);
        assert!(e.invited("bruno") && !e.invited("ana") && !e.invited("carla") && !e.invited(""));
        assert_eq!(e.place(), None);
        let p: Person = serde_json::from_value(serde_json::json!({"id": "d", "displayName": null, "username": "dani", "avatarUrl": null, "friend": true})).unwrap();
        assert_eq!(p.name(), "dani");
    }

    #[test]
    fn a_new_event_starts_on_the_day_picked_at_20_or_soon() {
        let d = |day: u32| NaiveDate::from_ymd_opt(2026, 11, day).unwrap();
        let noon = d(20).and_hms_opt(12, 25, 0).unwrap();
        assert_eq!(default_start(Some(d(23)), noon), d(23).and_hms_opt(20, 0, 0).unwrap());
        assert_eq!(default_start(Some(d(20)), noon), d(20).and_hms_opt(20, 0, 0).unwrap());
        assert_eq!(default_start(Some(d(20)), d(20).and_hms_opt(21, 10, 0).unwrap()), d(20).and_hms_opt(22, 0, 0).unwrap());
        assert_eq!(default_start(None, noon), d(20).and_hms_opt(13, 0, 0).unwrap());
    }

    #[test]
    fn an_event_is_ahead_then_happening_then_over() {
        let e = event("e", "2026-11-21T23:00:00Z");
        assert_eq!(e.phase(at("2026-11-21T22:00:00Z")), Phase::Upcoming);
        assert_eq!(e.phase(at("2026-11-21T23:30:00Z")), Phase::Now);
        assert_eq!(e.phase(at("2026-11-22T02:00:00Z")), Phase::Past);
        let list = vec![event("later", "2026-11-22T19:00:00Z"), e.clone()];
        assert_eq!(next(&list, at("2026-11-21T23:30:00Z")).map(|e| e.id.as_str()), Some("e"));
        assert_eq!(sorted(list).first().map(|e| e.id.as_str()), Some("e"));
    }

    #[test]
    fn a_month_is_six_weeks_from_the_language_s_first_day() {
        let sunday = month_grid(2026, 11, 0);
        assert_eq!(sunday.len(), 42);
        assert_eq!(sunday[0], NaiveDate::from_ymd_opt(2026, 11, 1).unwrap());
        let monday = month_grid(2026, 11, 1);
        assert_eq!(monday[0], NaiveDate::from_ymd_opt(2026, 10, 26).unwrap());
        assert_eq!(first_weekday("de"), 1);
        assert_eq!(first_weekday("pt-BR"), 0);
    }

    #[test]
    fn what_is_new_counts_events_in_and_people_out_of_mine() {
        let from_bruno = CalendarEvent { author_id: "bruno".into(), inserted_at: "2026-11-17T00:00:00Z".into(), ..event("b", "2026-11-21T23:00:00Z") };
        let mut mine = event("m", "2026-11-21T23:00:00Z");
        mine.attendees[1].declined = true;
        mine.attendees[1].declined_at = Some("2026-11-17T00:00:00Z".into());
        let list = vec![from_bruno, mine];
        assert_eq!(news_count(&list, "ana", Some(at("2026-11-16T00:00:00Z"))), 2);
        assert_eq!(news_count(&list, "ana", Some(at("2026-11-18T00:00:00Z"))), 0);
        assert_eq!(news_count(&list, "", None), 0);
    }

    #[test]
    fn how_far_in_words() {
        let now = at("2026-11-20T15:00:00Z");
        assert_eq!(relative(at("2026-11-20T15:10:00Z"), now), Some(Relative::Minutes(10)));
        assert_eq!(relative(at("2026-11-20T18:00:00Z"), now), Some(Relative::Hours(3)));
        assert_eq!(relative(at("2026-11-20T15:00:00Z"), at("2026-11-20T15:30:00Z")), None);
        assert!(matches!(relative(at("2026-11-25T15:00:00Z"), now), Some(Relative::Days(5))));
        assert!(matches!(relative(at("2026-11-17T15:00:00Z"), now), Some(Relative::DaysAgo(3))));
        assert!(matches!(relative(at("2026-12-04T15:00:00Z"), now), Some(Relative::Weeks(2))));
        assert!(matches!(relative(at("2026-11-06T15:00:00Z"), now), Some(Relative::WeeksAgo(2))));
    }

    #[test]
    fn day_distance_skips_today_and_tomorrow() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
        let day = |d: u32, m: u32| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        assert!(day_distance(today, today).is_none());
        assert!(day_distance(day(16, 11), today).is_none());
        assert!(matches!(day_distance(day(18, 11), today), Some(Relative::Days(3))));
        assert!(matches!(day_distance(day(27, 11), today), Some(Relative::Weeks(2))));
        assert!(matches!(day_distance(day(13, 11), today), Some(Relative::DaysAgo(2))));
    }
}
