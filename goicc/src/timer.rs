//! The lobby countdown as a state machine: `step` takes an event and returns what to do (write
//! `Timer.txt`, arm or cancel the wake) instead of doing it, so it can be tested without a clock,
//! a window or a disk.
//!
//! It follows the Java `AppTimer`: Play resumes a paused timer or starts a new one, Pause keeps the
//! time left, Stop writes `0:00` so the next Play restarts, Restart starts over from the chosen
//! length. When the count reaches zero, `Timer.txt` shows `0:00` for one second and then the
//! user's end text.

use crate::files::format_mmss;

#[derive(Clone, Debug, PartialEq)]
pub enum Timer {
    /// Not counting; Play counts down from `remaining`, or restarts when it is 0.
    Idle { remaining: u32 },
    /// Counting down `length` seconds from clock time `started_at`.
    Running { started_at: f64, length: u32 },
    /// Paused with `remaining` seconds left.
    Paused { remaining: u32 },
    /// Ran out; `Timer.txt` holds the end text.
    Finished,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    Play { now: f64, initial: u32 },
    Pause { now: f64 },
    Stop,
    Restart { now: f64, initial: u32 },
    /// The wake armed by `Effect::WakeAt` fired, or a frame polled.
    Tick { now: f64, end_text: &'a str },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    WriteFile(String),
    WakeAt(f64),
    CancelWake,
}

impl Timer {
    /// Seconds left to show, as of `now`.
    pub fn remaining(&self, now: f64) -> u32 {
        match *self {
            Timer::Idle { remaining } | Timer::Paused { remaining } => remaining,
            Timer::Running { started_at, length } => length.saturating_sub(elapsed(started_at, now)),
            Timer::Finished => 0,
        }
    }

    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        match (self.clone(), event) {
            (Timer::Running { .. }, Event::Play { .. }) => Vec::new(),
            (Timer::Idle { remaining } | Timer::Paused { remaining }, Event::Play { now, .. }) if remaining > 0 => {
                self.start(now, remaining)
            }
            (_, Event::Play { now, initial } | Event::Restart { now, initial }) => self.start(now, initial.max(1)),
            (Timer::Running { .. }, Event::Pause { now }) => {
                *self = Timer::Paused { remaining: self.remaining(now) };
                vec![Effect::CancelWake]
            }
            (_, Event::Pause { .. }) => Vec::new(),
            (_, Event::Stop) => {
                *self = Timer::Idle { remaining: 0 };
                vec![Effect::CancelWake, Effect::WriteFile(format_mmss(0))]
            }
            (Timer::Running { started_at, length }, Event::Tick { now, end_text }) => {
                let gone = elapsed(started_at, now);
                if gone > length {
                    *self = Timer::Finished;
                    vec![Effect::WriteFile(end_text.to_owned())]
                } else {
                    vec![Effect::WriteFile(format_mmss(length - gone)), Effect::WakeAt(started_at + f64::from(gone + 1))]
                }
            }
            (_, Event::Tick { .. }) => Vec::new(),
        }
    }

    fn start(&mut self, now: f64, length: u32) -> Vec<Effect> {
        *self = Timer::Running { started_at: now, length };
        vec![Effect::WriteFile(format_mmss(length)), Effect::WakeAt(now + 1.0)]
    }
}

/// Whole seconds from `started_at` to `now`, with a little slack so a wake that lands a hair
/// early still counts the second it was armed for.
fn elapsed(started_at: f64, now: f64) -> u32 {
    ((now - started_at).max(0.0) + 1e-3).floor() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(t: &mut Timer, now: f64) -> Vec<Effect> {
        t.step(Event::Tick { now, end_text: "GG" })
    }

    #[test]
    fn counts_down_then_shows_end_text() {
        let mut t = Timer::Idle { remaining: 0 };
        assert_eq!(t.step(Event::Play { now: 10.0, initial: 2 }), [Effect::WriteFile("0:02".into()), Effect::WakeAt(11.0)]);
        assert_eq!(tick(&mut t, 11.0), [Effect::WriteFile("0:01".into()), Effect::WakeAt(12.0)]);
        assert_eq!(tick(&mut t, 11.9995), [Effect::WriteFile("0:00".into()), Effect::WakeAt(13.0)]);
        assert_eq!(tick(&mut t, 13.0), [Effect::WriteFile("GG".into())]);
        assert_eq!(t, Timer::Finished);
        assert!(tick(&mut t, 14.0).is_empty());
    }

    #[test]
    fn pause_keeps_time_and_play_resumes() {
        let mut t = Timer::Idle { remaining: 0 };
        t.step(Event::Play { now: 0.0, initial: 240 });
        assert_eq!(t.step(Event::Pause { now: 5.5 }), [Effect::CancelWake]);
        assert_eq!(t, Timer::Paused { remaining: 235 });
        assert_eq!(t.step(Event::Play { now: 100.0, initial: 30 })[0], Effect::WriteFile("3:55".into()));
        assert_eq!(t.remaining(101.0), 234);
    }

    #[test]
    fn stop_writes_zero_and_next_play_restarts() {
        let mut t = Timer::Idle { remaining: 0 };
        t.step(Event::Play { now: 0.0, initial: 60 });
        assert_eq!(t.step(Event::Stop), [Effect::CancelWake, Effect::WriteFile("0:00".into())]);
        t.step(Event::Play { now: 50.0, initial: 90 });
        assert_eq!(t, Timer::Running { started_at: 50.0, length: 90 });
    }

    #[test]
    fn idle_with_time_left_resumes_from_it() {
        let mut t = Timer::Idle { remaining: 75 };
        t.step(Event::Play { now: 0.0, initial: 240 });
        assert_eq!(t.remaining(0.0), 75);
    }

    #[test]
    fn restart_and_play_while_running() {
        let mut t = Timer::Idle { remaining: 0 };
        t.step(Event::Play { now: 0.0, initial: 60 });
        assert!(t.step(Event::Play { now: 3.0, initial: 60 }).is_empty());
        t.step(Event::Restart { now: 30.0, initial: 120 });
        assert_eq!(t.remaining(31.0), 119);
    }

    #[test]
    fn a_late_wake_catches_up() {
        let mut t = Timer::Idle { remaining: 0 };
        t.step(Event::Play { now: 0.0, initial: 10 });
        assert_eq!(tick(&mut t, 4.2), [Effect::WriteFile("0:06".into()), Effect::WakeAt(5.0)]);
    }
}
