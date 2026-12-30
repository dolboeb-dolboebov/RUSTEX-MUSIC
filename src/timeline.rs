use std::time::{Duration, Instant};

const SEEK_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_PLAYHEAD_LEAD: f64 = 0.2;

#[derive(Default)]
pub struct Timeline {
    generation: u64,
    frame: Option<Frame>,
    preview: Option<f64>,
    pending_seek: Option<(f64, Instant)>,
}

struct Frame {
    position: f64,
    at: Instant,
    advancing: bool,
}

impl Timeline {
    pub fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn position(&mut self, measured: f64, duration: f64, advancing: bool, now: Instant) -> f64 {
        let measured = measured.clamp(0.0, duration);
        let position = if let Some((target, at)) = self.pending_seek {
            if (measured - target).abs() <= 0.1 || now.duration_since(at) >= SEEK_TIMEOUT {
                self.pending_seek = None;
                measured
            } else {
                target.clamp(0.0, duration)
            }
        } else {
            self.smooth(measured, duration, advancing, now)
        };
        self.frame = Some(Frame {
            position,
            advancing,
            at: now,
        });
        self.preview.unwrap_or(position).min(duration)
    }

    fn smooth(&self, measured: f64, duration: f64, advancing: bool, now: Instant) -> f64 {
        let Some(previous) = &self.frame else {
            return measured;
        };
        let elapsed = now.duration_since(previous.at).as_secs_f64();
        let projected = previous.position + elapsed;
        let error = measured - projected;
        if !advancing || !previous.advancing || elapsed > 0.25 || error.abs() > 0.5 {
            return measured;
        }

        // Advance on the render clock between media position updates and correct small drift gradually.
        let correction = error * elapsed / (0.12 + elapsed);
        (projected + correction)
            .min(measured + MAX_PLAYHEAD_LEAD)
            .max(previous.position)
            .min(duration)
    }

    pub fn scrub(
        &mut self,
        position: f64,
        changed: bool,
        dragging: bool,
        released: bool,
    ) -> Option<f64> {
        if dragging {
            if changed {
                self.preview = Some(position);
            }
            return None;
        }
        let preview = self.preview.take();
        if changed {
            Some(position)
        } else if released {
            preview
        } else {
            None
        }
    }

    pub fn cancel_preview(&mut self) {
        self.preview = None;
    }

    pub fn seeking(&mut self, target: f64, now: Instant) {
        self.frame = None;
        self.pending_seek = Some((target, now));
    }

    pub fn seek_pending(&self) -> bool {
        self.pending_seek.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advances_between_media_samples_and_stops_when_paused() {
        let mut timeline = Timeline::default();
        let now = Instant::now();
        assert_eq!(timeline.position(10.0, 60.0, true, now), 10.0);
        let next = now + Duration::from_millis(16);
        assert!(timeline.position(10.0, 60.0, true, next) > 10.0);
        let paused = next + Duration::from_millis(16);
        assert_eq!(timeline.position(10.02, 60.0, false, paused), 10.02);
        assert_eq!(
            timeline.position(10.02, 60.0, false, paused + SEEK_TIMEOUT),
            10.02
        );
    }

    #[test]
    fn previews_drag_then_holds_seek_target_until_media_catches_up() {
        let mut timeline = Timeline::default();
        let now = Instant::now();
        assert_eq!(timeline.scrub(35.0, true, true, false), None);
        assert_eq!(timeline.position(10.0, 60.0, true, now), 35.0);
        assert_eq!(timeline.scrub(42.0, true, true, false), None);
        assert_eq!(timeline.scrub(42.0, false, false, true), Some(42.0));

        timeline.seeking(42.0, now);
        let next = now + Duration::from_millis(16);
        assert_eq!(timeline.position(10.0, 60.0, true, next), 42.0);
        assert_eq!(timeline.position(42.05, 60.0, true, next), 42.05);
        assert!(!timeline.seek_pending());
    }

    #[test]
    fn recovers_after_a_seek_timeout_and_resets_for_the_next_track() {
        let mut timeline = Timeline::default();
        let now = Instant::now();
        timeline.seeking(42.0, now);
        assert_eq!(
            timeline.position(10.0, 60.0, false, now + SEEK_TIMEOUT),
            10.0
        );
        assert_eq!(timeline.scrub(35.0, true, true, false), None);
        timeline.reset();
        assert_eq!(timeline.scrub(35.0, false, false, true), None);
        assert_eq!(timeline.position(0.0, 10.0, true, now), 0.0);
    }
}
