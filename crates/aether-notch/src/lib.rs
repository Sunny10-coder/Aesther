//! Dynamic Top Notch state machine and spring model. The binary in main.rs
//! renders it; this library is unit-tested on its own.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Compact,
    Expanded,
    DualActivity,
    Notification,
    Media,
    FileTransfer,
    Timer,
    Warning,
    Application,
}

/// Live activity inputs gathered from the OS each tick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Activity {
    pub media_title: Option<String>,
    pub media_artist: Option<String>,
    pub media_playing: bool,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
    pub battery_low: bool,
}

/// Picks the notch state from live activity and hover.
pub fn resolve_state(activity: &Activity, hovered: bool) -> State {
    if hovered {
        return State::Expanded;
    }
    if activity.battery_low && !activity.battery_charging {
        return State::Warning;
    }
    let media = activity.media_title.is_some();
    let charging = activity.battery_charging;
    match (media, charging) {
        (true, true) => State::DualActivity,
        (true, false) => State::Media,
        (false, true) => State::Compact,
        (false, false) => State::Idle,
    }
}

/// Target width in pixels for each state.
pub fn target_width(state: State) -> f32 {
    match state {
        State::Idle => 180.0,
        State::Compact => 240.0,
        State::Media | State::Notification | State::Timer | State::Application => 320.0,
        State::DualActivity | State::FileTransfer | State::Warning => 380.0,
        State::Expanded => 460.0,
    }
}

/// Target height in pixels for each state.
pub fn target_height(state: State) -> f32 {
    match state {
        State::Expanded => 150.0,
        State::Idle => 34.0,
        _ => 44.0,
    }
}

/// Critically damped spring used for width/height morphing.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub omega: f32,
}

impl Spring {
    pub fn new(value: f32, omega: f32) -> Self {
        Self { value, velocity: 0.0, omega }
    }

    pub fn step(&mut self, target: f32, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let x = self.value - target;
        let w = self.omega;
        let e = (-w * dt).exp();
        let c2 = self.velocity + w * x;
        self.value = target + (x + c2 * dt) * e;
        self.velocity = (self.velocity - c2 * w * dt) * e;
    }

    pub fn settled(&self, target: f32) -> bool {
        (self.value - target).abs() < 0.5 && self.velocity.abs() < 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_without_activity() {
        assert_eq!(resolve_state(&Activity::default(), false), State::Idle);
    }

    #[test]
    fn hover_expands() {
        assert_eq!(resolve_state(&Activity::default(), true), State::Expanded);
    }

    #[test]
    fn media_and_charging_is_dual() {
        let a = Activity { media_title: Some("Song".into()), battery_charging: true, ..Default::default() };
        assert_eq!(resolve_state(&a, false), State::DualActivity);
    }

    #[test]
    fn low_battery_warns() {
        let a = Activity { battery_low: true, battery_percent: Some(8), ..Default::default() };
        assert_eq!(resolve_state(&a, false), State::Warning);
    }

    #[test]
    fn spring_converges_without_overshoot() {
        let mut s = Spring::new(180.0, 18.0);
        let mut max = 0.0f32;
        for _ in 0..240 {
            s.step(460.0, 1.0 / 120.0);
            max = max.max(s.value);
        }
        assert!(s.settled(460.0), "value {} velocity {}", s.value, s.velocity);
        assert!(max <= 460.6);
    }
}
