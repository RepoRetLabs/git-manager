//! Coalesce Editor scrollbar pulses so heading layout runs once per frame.
//!
//! GTK-free (md-v3 S1). Wired to Editor `vadjustment` in S3.

#![allow(dead_code)]

/// Dirty flag plus at most one armed flush. Wheel `value-changed` must not
/// call `heading_points` until the 16ms pulse fires.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScrollGate {
    dirty: bool,
    scheduled: bool,
}

/// What the page should arm after a pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollCue {
    None,
    Flush,
}

impl ScrollGate {
    /// First pulse of a burst arms one flush; later pulses only mark dirty.
    pub fn on_pulse(&mut self) -> ScrollCue {
        self.dirty = true;
        if self.scheduled {
            ScrollCue::None
        } else {
            self.scheduled = true;
            ScrollCue::Flush
        }
    }

    /// Timer fired. `true` means compute one Editor→Viewer anchor now.
    #[must_use]
    pub fn on_timer(&mut self) -> bool {
        self.scheduled = false;
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t14_first_pulse_arms_flush_later_pulses_coalesce() {
        let mut gate = ScrollGate::default();
        assert_eq!(gate.on_pulse(), ScrollCue::Flush);
        assert_eq!(gate.on_pulse(), ScrollCue::None);
        assert_eq!(gate.on_pulse(), ScrollCue::None);
        assert!(gate.dirty);
        assert!(gate.scheduled);
    }

    #[test]
    fn t15_many_pulses_before_flush_are_one_heading_pass() {
        let mut gate = ScrollGate::default();
        let mut flush = 0u32;
        let mut none = 0u32;
        for _ in 0..64 {
            match gate.on_pulse() {
                ScrollCue::Flush => flush += 1,
                ScrollCue::None => none += 1,
            }
        }
        assert_eq!(flush, 1);
        assert_eq!(none, 63);
        assert!(gate.on_timer());
        assert!(!gate.dirty);
        assert!(!gate.scheduled);
        assert!(!gate.on_timer());
    }

    #[test]
    fn t16_burst_flushes_then_next_pulse_arms_again() {
        let mut gate = ScrollGate::default();
        assert_eq!(gate.on_pulse(), ScrollCue::Flush);
        assert!(gate.on_timer());
        assert!(!gate.dirty);
        assert_eq!(gate.on_pulse(), ScrollCue::Flush);
        assert_eq!(gate.on_pulse(), ScrollCue::None);
        assert!(gate.on_timer());
        assert!(!gate.on_timer());
    }

    #[test]
    fn t17_idle_timer_without_dirty_does_not_flush() {
        let mut gate = ScrollGate {
            scheduled: true,
            ..ScrollGate::default()
        };
        assert!(!gate.on_timer());
        assert!(!gate.scheduled);
    }
}
