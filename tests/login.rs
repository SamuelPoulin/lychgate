use lychgate::greetd::Outcome;
use lychgate::login::{BLANK_AFTER, Effect, Event, HANDOVER, Pace, Phase, STILL_AFTER, Screen};

#[test]
fn a_wrong_password_fails_then_typing_clears_it() {
    let mut s = Screen::new(true);
    assert_eq!(s.step(Event::Submit), [Effect::Login]);
    assert_eq!(s.step(Event::Submit), [], "one check at a time");
    assert_eq!(s.step(Event::Answer(Outcome::Denied)), [Effect::ClearPassword]);
    assert!(s.signals(0).fail > 0.99);
    s.step(Event::Tick(2.0));
    assert!(s.signals(0).fail < 0.1, "the failure fades");
    s.step(Event::Typed);
    assert_eq!(s.phase, Phase::Idle);
    assert!(s.signals(1).typing > 0.99);
}

#[test]
fn a_failure_to_log_in_says_why() {
    let mut s = Screen::new(true);
    s.step(Event::Submit);
    let effects = s.step(Event::Answer(Outcome::Failed("greetd: gone".into())));
    assert_eq!(effects, [Effect::ClearPassword, Effect::Notice("greetd: gone".into())]);
    assert_eq!(s.step(Event::Typed), [Effect::ClearNotice], "typing again clears it");
}

#[test]
fn the_greeter_hands_over_after_the_success_effect() {
    let mut s = Screen::new(true);
    s.step(Event::Submit);
    assert_eq!(s.step(Event::Answer(Outcome::Started)), []);
    assert_eq!(s.step(Event::Tick(HANDOVER / 2.0)), []);
    assert!(s.signals(0).success > 0.0);
    assert_eq!(s.step(Event::Tick(HANDOVER + 0.1)), [Effect::Quit]);
}

#[test]
fn without_greetd_a_success_plays_then_resets() {
    let mut s = Screen::new(false);
    s.step(Event::Submit);
    s.step(Event::Answer(Outcome::Started));
    assert_eq!(s.step(Event::Tick(5.0)), [Effect::ClearPassword]);
    assert_eq!(s.phase, Phase::Idle);
}

#[test]
fn the_screen_rests_when_left_alone() {
    let mut s = Screen::new(true);
    assert_eq!(
        s.frame_interval(true),
        Some(1.0 / 30.0),
        "an animated theme runs while live"
    );
    assert_eq!(s.frame_interval(false), None);
    assert_eq!(s.rest(30.0), Some(30.0), "a still theme wakes for the clock");

    s.step(Event::Tick(STILL_AFTER));
    assert_eq!(s.pace(), Pace::Still);
    assert_eq!(s.frame_interval(true), None);
    let time = s.signals(0).time;
    s.step(Event::Tick(STILL_AFTER + 10.0));
    assert_eq!(s.signals(0).time, time, "the theme's clock stops");

    s.step(Event::Tick(BLANK_AFTER));
    assert_eq!((s.pace(), s.rest(30.0)), (Pace::Blank, None));

    s.step(Event::Input(BLANK_AFTER + 1000.0));
    assert_eq!(s.pace(), Pace::Live);
    s.step(Event::Tick(BLANK_AFTER + 1000.5));
    assert!(
        (s.signals(0).time - time - 0.5).abs() < 1e-3,
        "waking doesn't skip the theme ahead"
    );
}

#[test]
fn effects_get_frames_even_on_a_still_theme() {
    let mut s = Screen::new(true);
    s.step(Event::Submit);
    assert_eq!(s.frame_interval(false), Some(1.0 / 60.0));
}
