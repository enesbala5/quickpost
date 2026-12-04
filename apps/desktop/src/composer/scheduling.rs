//! State transitions for the date and time picker.
use chrono::{Duration as ChronoDuration, Local, NaiveDate};
use gpui::{App, Context, Window};

use super::{Composer, Screen};
use crate::schedule;

impl Composer {
    pub fn open_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_schedule() || self.locked() || self.conflict {
            return;
        }
        let local = self
            .draft
            .schedule
            .as_ref()
            .and_then(|s| schedule::local(&s.at))
            .unwrap_or_else(|| Local::now() + ChronoDuration::hours(1));
        use chrono::TimeZone as _;
        let clock = if self.draft.schedule.is_none() {
            "%H:%M"
        } else if Local
            .from_local_datetime(&local.naive_local())
            .single()
            .is_some()
        {
            "%H:%M:%S"
        } else {
            "%H:%M:%S%:z"
        };
        self.calendar.update(cx, |calendar, cx| {
            calendar.set_date(local.date_naive(), window, cx)
        });
        self.time.update(cx, |input, cx| {
            input.set_value(local.format(clock).to_string(), window, cx)
        });
        self.message = None;
        self.screen(Screen::Schedule, window, cx);
        self.time.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn schedule_day(&self, cx: &App) -> Option<NaiveDate> {
        self.calendar.read(cx).date().start()
    }

    pub fn move_day(&mut self, offset: i64, window: &mut Window, cx: &mut Context<Self>) {
        let day = self
            .schedule_day(cx)
            .unwrap_or_else(|| Local::now().date_naive());
        if let Some(day) = day.checked_add_signed(ChronoDuration::days(offset)) {
            self.calendar
                .update(cx, |calendar, cx| calendar.set_date(day, window, cx));
            cx.notify();
        }
    }

    pub fn apply_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .schedule_day(cx)
            .ok_or_else(|| anyhow::anyhow!("Select a date"))
            .and_then(|day| {
                schedule::parse(day, self.time.read(cx).value().as_str(), Local::now())
            });
        match result {
            Ok(schedule) => {
                self.draft.schedule = Some(schedule);
                self.changed(window, cx);
                self.message = None;
                self.screen(Screen::Compose, window, cx);
            }
            Err(error) => self.failed(error, cx),
        }
    }

    pub fn clear_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.schedule.take().is_some() {
            self.changed(window, cx);
        }
        self.message = None;
        self.screen(Screen::Compose, window, cx);
    }
}
