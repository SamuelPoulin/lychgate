//! The login screen's behaviour as a state machine: events in, effects out, no threads, timers
//! or windows. The app feeds it time and input and carries out what it asks for.

use crate::greetd::Outcome;

/// Seconds the success effect plays before the greeter hands over to the session.
pub const HANDOVER: f64 = 1.6;
/// Seconds without input before the theme holds still, then before the screen goes black.
pub const STILL_AFTER: f64 = 60.0;
pub const BLANK_AFTER: f64 = 300.0;
/// Frame rates for theme animation and for the pass/fail effects.
pub const THEME_FPS: f64 = 30.0;
pub const EFFECT_FPS: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// PAM is checking the password.
    Checking,
    Failed {
        at: f64,
    },
    Welcome {
        at: f64,
    },
}

/// How hard the screen works, from how long it's been left alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Live,
    Still,
    Blank,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Time passed; seconds since start.
    Tick(f64),
    /// Any key or mouse movement, at that time.
    Input(f64),
    /// The password changed.
    Typed,
    Submit,
    Answer(Outcome),
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    /// Check the password, then answer with `Event::Answer`.
    Login,
    ClearPassword,
    Notice(String),
    ClearNotice,
    /// Hand over to the session.
    Quit,
}

/// What layers react to, as shaders see it (`lg` in prelude.wgsl).
#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    pub time: f32,
    pub typing: f32,
    pub since_key: f32,
    pub fail: f32,
    pub success: f32,
    pub chars: f32,
}

#[derive(Debug)]
pub struct Screen {
    pub phase: Phase,
    /// Whether greetd runs us: a success hands over instead of resetting.
    pub greeter: bool,
    now: f64,
    typed_at: f64,
    active_at: f64,
    /// The theme's clock, which only runs while the screen is live.
    theme_time: f64,
}

impl Screen {
    pub fn new(greeter: bool) -> Screen {
        Screen {
            phase: Phase::Idle,
            greeter,
            now: 0.0,
            typed_at: f64::NEG_INFINITY,
            active_at: 0.0,
            theme_time: 0.0,
        }
    }

    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Tick(t) => return self.tick(t),
            // Ticks stop while the screen rests: catch up, so the theme's clock doesn't count the rest.
            Event::Input(t) => {
                self.now = self.now.max(t);
                self.active_at = t;
            }
            Event::Typed => {
                self.typed_at = self.now;
                if let Phase::Failed { .. } = self.phase {
                    self.phase = Phase::Idle
                }
                return vec![Effect::ClearNotice];
            }
            Event::Submit if matches!(self.phase, Phase::Idle | Phase::Failed { .. }) => {
                self.phase = Phase::Checking;
                return vec![Effect::Login];
            }
            Event::Submit => {}
            Event::Answer(outcome) => return self.answer(outcome),
        }
        vec![]
    }

    fn tick(&mut self, t: f64) -> Vec<Effect> {
        if self.pace() == Pace::Live {
            self.theme_time += (t - self.now).max(0.0)
        }
        self.now = t;
        match self.phase {
            Phase::Welcome { at } if self.greeter && t - at > HANDOVER => vec![Effect::Quit],
            // Without greetd there's no session to start: play the success, then reset.
            Phase::Welcome { at } if !self.greeter && t - at > 3.0 => {
                self.phase = Phase::Idle;
                vec![Effect::ClearPassword]
            }
            _ => vec![],
        }
    }

    fn answer(&mut self, outcome: Outcome) -> Vec<Effect> {
        let at = self.now;
        match outcome {
            Outcome::Started => {
                self.phase = Phase::Welcome { at };
                vec![]
            }
            Outcome::Denied => {
                self.phase = Phase::Failed { at };
                vec![Effect::ClearPassword]
            }
            Outcome::Failed(why) => {
                self.phase = Phase::Failed { at };
                vec![Effect::ClearPassword, Effect::Notice(why)]
            }
        }
    }

    pub fn pace(&self) -> Pace {
        let idle = self.now - self.active_at;
        if idle >= BLANK_AFTER {
            Pace::Blank
        } else if idle >= STILL_AFTER {
            Pace::Still
        } else {
            Pace::Live
        }
    }

    pub fn signals(&self, chars: usize) -> Signals {
        let since = |at: f64| (self.now - at).clamp(0.0, 1e4) as f32;
        let (fail, success) = match self.phase {
            Phase::Failed { at } => ((-since(at) * 1.5).exp(), 0.0),
            Phase::Welcome { at } => (0.0, smoothstep(since(at) / 1.5)),
            _ => (0.0, 0.0),
        };
        Signals {
            time: self.theme_time as f32,
            typing: (-since(self.typed_at) * 4.0).exp(),
            since_key: since(self.typed_at),
            fail,
            success,
            chars: chars as f32,
        }
    }

    /// The form's sideways shake after a wrong password, in points.
    pub fn shake(&self) -> f32 {
        match self.phase {
            Phase::Failed { at } if self.now - at < 0.6 => {
                let k = (self.now - at) as f32;
                (k * 50.0).sin() * 8.0 * (-k * 6.0).exp()
            }
            _ => 0.0,
        }
    }

    /// Seconds between frames while something moves on its own: an effect, or an `animated`
    /// theme while the screen is live. None when nothing does.
    pub fn frame_interval(&self, animated: bool) -> Option<f64> {
        let effect = match self.phase {
            Phase::Checking | Phase::Welcome { .. } => true,
            Phase::Failed { at } => self.now - at < 2.0,
            Phase::Idle => false,
        };
        if effect {
            Some(1.0 / EFFECT_FPS)
        } else {
            (animated && self.pace() == Pace::Live).then_some(1.0 / THEME_FPS)
        }
    }

    /// Seconds to sleep while nothing moves: until the clock turns over (`to_minute`) or the pace
    /// drops. None once the screen is blank, until input.
    pub fn rest(&self, to_minute: f64) -> Option<f64> {
        let idle = self.now - self.active_at;
        let next = match self.pace() {
            Pace::Live => STILL_AFTER,
            Pace::Still => BLANK_AFTER,
            Pace::Blank => return None,
        };
        Some(to_minute.min(next - idle).max(0.05))
    }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
