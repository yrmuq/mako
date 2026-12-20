use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Open,
    Close,
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub kind: Kind,
    pub height: u32,
    from: u32,
    to: u32,
    started: Option<Instant>,
}

impl Motion {
    pub fn new(kind: Kind, from: u32, to: u32) -> Self {
        Self {
            kind,
            height: from,
            from,
            to,
            started: None,
        }
    }

    // Plasma limits travel to eight lines and fades taller windows during the slide.
    pub fn slide(&self, height: u32, line: f32) -> (u32, u32) {
        let travel = line.round() as u32 * 8;
        if height <= travel {
            return (self.height, u32::MAX);
        }
        let visible = f64::from(self.height.min(height)) / f64::from(height);
        let offset = (f64::from(travel) * (1. - visible)).round() as u32;
        (
            height - offset,
            (visible * f64::from(u32::MAX)).round() as u32,
        )
    }

    // Start the clock on the first presented frame.
    pub fn advance(&mut self, now: Instant) -> bool {
        let start = *self.started.get_or_insert(now);
        // KWin Sliding Popups uses a 200 ms OutCubic timeline, reversed for dismissal.
        let t = (now.saturating_duration_since(start).as_secs_f32() / 0.20).min(1.);
        let eased = if self.to > self.from {
            1. - (1. - t).powi(3)
        } else {
            t.powi(3)
        };
        self.height =
            (self.from as f32 + (self.to as f32 - self.from as f32) * eased).round() as u32;
        t >= 1. || self.height == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn opening_waits_for_the_first_frame_and_reverses_without_a_jump() {
        let mut open = Motion::new(Kind::Open, 1, 300);
        let start = Instant::now() + Duration::from_secs(2);
        assert!(!open.advance(start));
        assert_eq!(open.height, 1);
        assert!(!open.advance(start + Duration::from_millis(80)));
        assert!((2..300).contains(&open.height));
        let mut close = Motion::new(Kind::Close, open.height, 0);
        close.advance(start);
        assert_eq!(close.height, open.height);
        assert!(close.advance(start + Duration::from_millis(200)));
        assert_eq!(close.height, 0);
    }
    #[test]
    fn only_tall_windows_need_a_fade() {
        let close = Motion::new(Kind::Close, 160, 0);
        assert_eq!(close.slide(320, 16.), (256, 1 << 31));
        assert_eq!(close.slide(160, 20.), (160, u32::MAX));
    }
}
