//! The app's own alarm clock: alarms (once, on chosen days) and timers, kept on this machine.
//!
//! [`Book`] is the rules, with no clock of its own, so they are tested without waiting.
//! [`Alarms`] is the running thing: one thread that sleeps until the next alarm. With no alarm
//! on, it waits for good, and costs nothing. It looks again at least every
//! [`LOOK`], so a computer that slept, or whose clock was changed, is noticed.
//!
//! An alarm that came due while the app was closed or the computer slept is told as missed,
//! never rung late.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, NaiveTime, TimeZone};

/// How long one rings before it gives up.
pub const RING: Duration = Duration::from_secs(60);
/// How late one can be and still ring.
const LATE: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(20);
/// "Snooze", unless told how long.
pub const SNOOZE_MIN: u32 = 5;
/// The most there can be.
pub const MAX: usize = 50;
pub const MAX_LABEL: usize = 60;

/// Every day, and Monday to Friday (bit 0 is Monday).
pub const DAILY: u8 = 0b111_1111;
pub const WEEKDAYS: u8 = 0b001_1111;

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Alarm {
    pub id: u32,
    /// When it rings next (unix ms).
    pub at: i64,
    /// The days it repeats on; none: it rings once and goes.
    pub days: u8,
    pub label: String,
    /// Asked for as a time from now ("in 10 minutes").
    pub timer: bool,
    pub on: bool,
    /// When a timer was started (unix ms; 0: not known).
    pub since: i64,
}

impl Alarm {
    /// When it rings, on this machine's clock.
    pub fn local(&self) -> DateTime<Local> {
        Local.timestamp_millis_opt(self.at).single().unwrap_or_else(Local::now)
    }

    pub fn time(&self) -> String {
        self.local().format("%H:%M").to_string()
    }
}

/// The next `hour`:`minute` after `now` on one of `days` (none: any day).
pub fn next_at(hour: u32, minute: u32, days: u8, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    (0..=7u64).find_map(|n| {
        let day = now.date_naive().checked_add_days(Days::new(n))?;
        let wanted = days == 0 || days & (1 << day.weekday().num_days_from_monday()) != 0;
        // An hour the clocks skip has no such moment that day.
        let at = Local.from_local_datetime(&day.and_time(time)).earliest()?;
        (wanted && at > now).then_some(at)
    })
}

/// What happened, for the app to tell.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// It is ringing now.
    Rang(Alarm),
    /// It stopped: someone stopped it, or (`missed`) nobody did.
    Ended { alarm: Alarm, missed: bool },
    /// It came due while nothing could ring.
    Late(Alarm),
}

/// The alarms and the one ringing.
#[derive(Debug, Clone, Default)]
pub struct Book {
    pub list: Vec<Alarm>,
    ringing: Option<(Alarm, i64)>,
}

impl Book {
    pub fn new(list: Vec<Alarm>) -> Self {
        Self { list, ringing: None }
    }

    pub fn ringing(&self) -> Option<&Alarm> {
        self.ringing.as_ref().map(|(a, _)| a)
    }

    fn add(&mut self, at: i64, days: u8, label: &str, since: Option<i64>) -> Option<Alarm> {
        if self.list.len() >= MAX {
            return None;
        }
        let id = self.list.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        let label = label.trim().chars().take(MAX_LABEL).collect();
        let alarm = Alarm { id, at, days, label, timer: since.is_some(), on: true, since: since.unwrap_or(0) };
        self.list.push(alarm.clone());
        self.list.sort_by_key(|a| a.at);
        Some(alarm)
    }

    pub fn add_at(&mut self, hour: u32, minute: u32, days: u8, label: &str, now: DateTime<Local>) -> Option<Alarm> {
        let at = next_at(hour, minute, days, now)?.timestamp_millis();
        self.add(at, days, label, None)
    }

    pub fn add_timer(&mut self, after: Duration, label: &str, now: DateTime<Local>) -> Option<Alarm> {
        let now = now.timestamp_millis();
        self.add(now + after.as_millis() as i64, 0, label, Some(now))
    }

    pub fn remove(&mut self, id: u32) {
        self.list.retain(|a| a.id != id);
    }

    /// Turns one on or off; on again, it rings at its next time.
    pub fn set_on(&mut self, id: u32, on: bool, now: DateTime<Local>) {
        if let Some(a) = self.list.iter_mut().find(|a| a.id == id) {
            a.on = on;
            if on && a.at <= now.timestamp_millis() {
                let t = a.local();
                use chrono::Timelike;
                a.at = next_at(t.hour(), t.minute(), a.days, now).map_or(a.at, |n| n.timestamp_millis());
            }
        }
    }

    /// Stops the one ringing.
    pub fn stop(&mut self) -> Option<Event> {
        self.ringing.take().map(|(alarm, _)| Event::Ended { alarm, missed: false })
    }

    /// Stops the one ringing and has it ring again in `minutes`.
    pub fn snooze(&mut self, minutes: u32, now: DateTime<Local>) -> Option<Event> {
        let (alarm, _) = self.ringing.take()?;
        self.add_timer(Duration::from_secs(u64::from(minutes.max(1)) * 60), &alarm.label, now);
        Some(Event::Ended { alarm, missed: false })
    }

    /// Looks at the clock. What rang once goes; what repeats moves to its next day.
    pub fn tick(&mut self, now: DateTime<Local>) -> Vec<Event> {
        let ms = now.timestamp_millis();
        let mut events = Vec::new();
        if let Some((alarm, since)) = self.ringing.clone() {
            // Also when the clock went back: it doesn't ring for good.
            if ms - since >= RING.as_millis() as i64 || ms < since {
                self.ringing = None;
                events.push(Event::Ended { alarm, missed: true });
            }
        }
        let due: Vec<Alarm> = self.list.iter().filter(|a| a.on && a.at <= ms).cloned().collect();
        for alarm in due {
            match self.list.iter_mut().find(|a| a.id == alarm.id) {
                Some(a) if a.days != 0 => {
                    use chrono::Timelike;
                    let t = a.local();
                    a.at = next_at(t.hour(), t.minute(), a.days, now).map_or(i64::MAX, |n| n.timestamp_millis());
                }
                _ => self.list.retain(|a| a.id != alarm.id),
            }
            if ms - alarm.at > LATE.as_millis() as i64 {
                events.push(Event::Late(alarm));
                continue;
            }
            // Two at once: the newer one takes over.
            if let Some((old, _)) = self.ringing.replace((alarm.clone(), ms)) {
                events.push(Event::Ended { alarm: old, missed: false });
            }
            events.push(Event::Rang(alarm));
        }
        self.list.sort_by_key(|a| a.at);
        events
    }

    /// How long until there is something to do; none: nothing to wait for.
    fn wait(&self, now_ms: i64) -> Option<Duration> {
        if self.ringing.is_some() {
            return Some(Duration::from_millis(500));
        }
        let next = self.list.iter().filter(|a| a.on).map(|a| a.at).min()?;
        Some(Duration::from_millis((next - now_ms).max(0) as u64 + 5).min(LOOK))
    }
}

struct Shared {
    book: Mutex<Book>,
    changed: Condvar,
}

/// The alarm clock of this app, shared by its threads.
#[derive(Clone)]
pub struct Alarms {
    shared: Arc<Shared>,
    tell: Arc<dyn Fn(Event) + Send + Sync>,
}

impl Alarms {
    /// Starts the clock over the saved alarms. `tell` hears what happens; `ring` plays the
    /// sound once and says how long it lasts; `hush` silences it.
    pub fn start(
        tell: impl Fn(Event) + Send + Sync + 'static,
        ring: impl Fn() -> Duration + Send + 'static,
        hush: impl Fn() + Send + 'static,
    ) -> Self {
        let list = crate::config::Config::load().alarms;
        let shared = Arc::new(Shared { book: Mutex::new(Book::new(list)), changed: Condvar::new() });
        let alarms = Self { shared, tell: Arc::new(tell) };
        let clock = alarms.clone();
        let spawned = std::thread::Builder::new().name("alarms".into()).spawn(move || clock.run(ring, hush));
        if let Err(e) = spawned {
            tracing::error!("alarm thread failed to start: {e}");
        }
        alarms
    }

    fn run(&self, ring: impl Fn() -> Duration, hush: impl Fn()) {
        let mut sounding = false;
        let mut again = std::time::Instant::now();
        loop {
            let (events, ringing, wait, seen) = {
                let mut book = self.book();
                let before = book.list.clone();
                let events = book.tick(Local::now());
                if book.list != before {
                    save(&book);
                }
                (events, book.ringing.is_some(), book.wait(Local::now().timestamp_millis()), book.list.clone())
            };
            for e in events {
                (self.tell)(e);
            }
            if ringing && std::time::Instant::now() >= again {
                again = std::time::Instant::now() + ring() + Duration::from_millis(600);
                sounding = true;
            } else if !ringing && sounding {
                hush();
                sounding = false;
                again = std::time::Instant::now();
            }
            let book = self.book();
            // Changed while the lock was free: look again at once.
            if book.ringing.is_some() != ringing || book.list != seen {
                continue;
            }
            match wait {
                Some(time) => drop(self.shared.changed.wait_timeout(book, time)),
                None => drop(self.shared.changed.wait(book)),
            }
        }
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.shared.book.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change<T>(&self, f: impl FnOnce(&mut Book) -> T) -> T {
        let mut book = self.book();
        let out = f(&mut book);
        save(&book);
        drop(book);
        self.shared.changed.notify_all();
        out
    }

    pub fn list(&self) -> Vec<Alarm> {
        self.book().list.clone()
    }

    pub fn ringing(&self) -> Option<Alarm> {
        self.book().ringing().cloned()
    }

    pub fn add_at(&self, hour: u32, minute: u32, days: u8, label: &str) -> Option<Alarm> {
        self.change(|b| b.add_at(hour, minute, days, label, Local::now()))
    }

    pub fn add_timer(&self, after: Duration, label: &str) -> Option<Alarm> {
        self.change(|b| b.add_timer(after, label, Local::now()))
    }

    pub fn remove(&self, id: u32) {
        self.change(|b| b.remove(id));
    }

    pub fn set_on(&self, id: u32, on: bool) {
        self.change(|b| b.set_on(id, on, Local::now()));
    }

    pub fn stop(&self) {
        if let Some(e) = self.change(Book::stop) {
            (self.tell)(e);
        }
    }

    pub fn snooze(&self, minutes: u32) {
        if let Some(e) = self.change(|b| b.snooze(minutes, Local::now())) {
            (self.tell)(e);
        }
    }
}

fn save(book: &Book) {
    let list = book.list.clone();
    crate::config::update(|c| c.alarms = list);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-24 is a Tuesday.
    fn at(day: u32, h: u32, m: u32, s: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, day, h, m, s).unwrap()
    }

    #[test]
    fn the_next_time_is_today_or_the_next_wanted_day() {
        let now = at(24, 16, 0, 0);
        assert_eq!(next_at(17, 0, 0, now), Some(at(24, 17, 0, 0)));
        assert_eq!(next_at(16, 0, 0, now), Some(at(25, 16, 0, 0)), "this very minute is tomorrow's");
        assert_eq!(next_at(7, 30, WEEKDAYS, at(27, 8, 0, 0)), Some(at(30, 7, 30, 0)), "past Friday's: Monday");
        assert_eq!(next_at(7, 30, 1 << 1, now).map(|t| t.date_naive().to_string()), Some("2026-12-01".into()), "past Tuesday's: the next one");
        assert_eq!(next_at(24, 0, 0, now), None);
    }

    #[test]
    fn one_rings_once_and_goes_until_stopped_or_given_up() {
        let mut b = Book::default();
        b.add_at(17, 0, 0, "  raid  ", at(24, 16, 0, 0)).unwrap();
        assert!(b.tick(at(24, 16, 59, 59)).is_empty());
        assert!(matches!(&b.tick(at(24, 17, 0, 0))[..], [Event::Rang(a)] if a.label == "raid" && a.time() == "17:00"));
        assert!(b.list.is_empty() && b.ringing().is_some());
        assert!(b.tick(at(24, 17, 0, 30)).is_empty());
        assert!(matches!(&b.tick(at(24, 17, 1, 0))[..], [Event::Ended { missed: true, .. }]));
        assert!(b.ringing().is_none() && b.stop().is_none());
    }

    #[test]
    fn what_repeats_moves_on_and_snooze_rings_again() {
        let mut b = Book::default();
        b.add_at(7, 0, DAILY, "", at(24, 6, 0, 0)).unwrap();
        assert_eq!(b.tick(at(24, 7, 0, 1)).len(), 1);
        assert_eq!(b.list[0].local(), at(25, 7, 0, 0));
        assert!(matches!(b.snooze(5, at(24, 7, 0, 10)), Some(Event::Ended { missed: false, .. })));
        assert_eq!(b.list[0].local(), at(24, 7, 5, 10));
        assert!(matches!(&b.tick(at(24, 7, 5, 10))[..], [Event::Rang(a)] if a.timer));
    }

    #[test]
    fn one_that_came_due_with_the_app_closed_is_told_not_rung() {
        let mut b = Book::default();
        b.add_at(17, 0, 0, "", at(24, 16, 0, 0)).unwrap();
        b.add_timer(Duration::from_secs(600), "", at(24, 16, 0, 0)).unwrap();
        let events = b.tick(at(24, 18, 0, 0));
        assert!(events.len() == 2 && events.iter().all(|e| matches!(e, Event::Late(_))));
        assert!(b.ringing().is_none() && b.list.is_empty());
    }

    #[test]
    fn off_it_waits_for_nothing_and_on_again_it_is_the_next_time() {
        let mut b = Book::default();
        assert_eq!(b.wait(0), None, "no alarm: nothing to wake for");
        let a = b.add_at(17, 0, 0, "", at(24, 16, 0, 0)).unwrap();
        assert!(b.wait(at(24, 16, 0, 0).timestamp_millis()).unwrap() <= LOOK);
        b.set_on(a.id, false, at(24, 16, 1, 0));
        assert_eq!(b.wait(0), None);
        assert!(b.tick(at(24, 17, 0, 0)).is_empty());
        b.set_on(a.id, true, at(24, 18, 0, 0));
        assert_eq!(b.list[0].local(), at(25, 17, 0, 0));
        b.remove(a.id);
        assert!(b.list.is_empty());
        for _ in 0..MAX {
            assert!(b.add_timer(Duration::from_secs(60), "", at(24, 18, 0, 0)).is_some());
        }
        assert!(b.add_timer(Duration::from_secs(60), "", at(24, 18, 0, 0)).is_none(), "not without end");
    }
}
