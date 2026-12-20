use crate::settings::{DateFormat, Settings, TimeFormat};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}

impl LocalTime {
    // Calculate from wall time on every wake. A late frame, sleep or a clock
    // adjustment must never introduce a permanent offset.
    pub fn next_tick_ms(self, seconds: bool) -> u32 {
        let remaining = if seconds {
            1
        } else {
            60 - u32::from(self.second.min(59))
        };
        remaining * 1000 - u32::from(self.millis)
    }

    pub fn formatted(self, settings: &Settings) -> String {
        let mut time = String::with_capacity(11);
        self.write_time(settings, &mut time);
        time
    }

    pub fn write_time(self, settings: &Settings, time: &mut String) {
        time.clear();
        match settings.time_format {
            TimeFormat::Twelve => write!(time, "{}", (self.hour + 11) % 12 + 1),
            TimeFormat::TwentyFour => write!(time, "{:02}", self.hour),
        }
        .unwrap();
        write!(time, ":{:02}", self.minute).unwrap();
        if settings.show_seconds {
            write!(time, ":{:02}", self.second).unwrap();
        }
        if settings.time_format == TimeFormat::Twelve {
            time.push_str(if self.hour < 12 { " AM" } else { " PM" });
        }
    }

    pub fn date(self, format: DateFormat) -> String {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        let month = MONTHS[usize::from(self.month.clamp(1, 12) - 1)];
        match format {
            DateFormat::None => String::new(),
            DateFormat::Short => format!("{}/{}", self.month, self.day),
            DateFormat::Long => format!("{} {}, {}", &month[..3], self.day, self.year),
            DateFormat::Full => format!("{}, {} {}", DAYS[self.weekday as usize], month, self.day),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_noon_and_end_of_day() {
        let mut time = LocalTime {
            year: 2026,
            month: 12,
            day: 20,
            weekday: 0,
            ..Default::default()
        };
        let mut s = Settings::default();
        assert_eq!(time.formatted(&s), "12:00 AM");
        time.hour = 12;
        assert_eq!(time.formatted(&s), "12:00 PM");
        time.hour = 23;
        time.minute = 59;
        time.second = 9;
        s.show_seconds = true;
        assert_eq!(time.formatted(&s), "11:59:09 PM");
        time.hour = 0;
        s.time_format = TimeFormat::TwentyFour;
        assert_eq!(time.formatted(&s), "00:59:09");
        assert_eq!(time.date(DateFormat::Short), "12/20");
        assert_eq!(time.date(DateFormat::Long), "Dec 20, 2026");
        assert_eq!(time.date(DateFormat::Full), "Sunday, December 20");
        assert!(time.date(DateFormat::None).is_empty());
    }

    #[test]
    fn aligns_both_cadences_even_after_a_late_tick() {
        let mut time = LocalTime::default();
        assert_eq!(time.next_tick_ms(false), 60_000);
        time.second = 42;
        time.millis = 725;
        assert_eq!(time.next_tick_ms(false), 17_275);
        assert_eq!(time.next_tick_ms(true), 275);
        time.second = 59;
        time.millis = 999;
        assert_eq!(time.next_tick_ms(false), 1);
    }
}
