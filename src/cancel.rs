//! Diktat abbrechen: Taste zweimal kurz drücken oder den Auslöser gedrückt halten.

use std::time::{Duration, Instant};

/// Zweiter Druck innerhalb dieser Zeit bricht ab.
const DOUBLE: Duration = Duration::from_millis(500);
/// So lange muss der Auslöser gehalten werden.
pub const HOLD: Duration = Duration::from_millis(700);
/// Kürzere Drücke zeigen noch keinen Fortschritt.
const TAP: Duration = Duration::from_millis(150);

pub fn double(last: &mut Option<Instant>, now: Instant) -> bool {
    let hit = last.is_some_and(|t| now.duration_since(t) <= DOUBLE);
    *last = (!hit).then_some(now);
    hit
}

/// Fortschritt des Haltens von 0 bis 1, `None` solange es noch ein Antippen sein kann.
pub fn progress(held: Duration) -> Option<f32> {
    (held > TAP).then(|| ((held - TAP).as_secs_f32() / (HOLD - TAP).as_secs_f32()).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_quick_presses_cancel_once() {
        let (t, mut last) = (Instant::now(), None);
        assert!(!double(&mut last, t));
        assert!(!double(&mut last, t + Duration::from_millis(900)));
        assert!(double(&mut last, t + Duration::from_millis(1100)));
        assert!(!double(&mut last, t + Duration::from_millis(1200)));
    }

    #[test]
    fn a_tap_shows_no_progress() {
        assert_eq!(progress(Duration::from_millis(100)), None);
        assert!(progress(Duration::from_millis(400)).unwrap() < 0.6);
        assert_eq!(progress(HOLD), Some(1.0));
    }
}
