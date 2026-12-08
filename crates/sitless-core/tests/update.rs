//! The update flow: when Sitless may check for an update and when it may
//! install one. It must ask before installing, and checks can be turned off.

use proptest::prelude::*;
use sitless_core::update::{Check, UpdateEffect, UpdateEvent, UpdateFlow};

fn arb_event() -> impl Strategy<Value = UpdateEvent> {
    prop_oneof![
        Just(UpdateEvent::CheckRequested(Check::Automatic)),
        Just(UpdateEvent::CheckRequested(Check::Manual)),
        (0u8..4).prop_map(|minor| UpdateEvent::Found(format!("0.{minor}.0"))),
        Just(UpdateEvent::NothingNew),
        Just(UpdateEvent::Failed),
        any::<bool>().prop_map(|install| UpdateEvent::Answered { install }),
        any::<bool>().prop_map(UpdateEvent::SetEnabled),
    ]
}

proptest! {
    /// Every install follows a "yes" from the user to the version they were
    /// asked about, with no other question in between.
    #[test]
    fn never_installs_without_a_yes(
        enabled in any::<bool>(),
        events in prop::collection::vec(arb_event(), 0..200),
    ) {
        let mut flow = UpdateFlow::new(enabled);
        let mut asked: Option<String> = None;
        for event in events {
            let yes = matches!(event, UpdateEvent::Answered { install: true });
            let (next, effects) = flow.step(event);
            for effect in effects {
                match effect {
                    UpdateEffect::Ask(v) => asked = Some(v),
                    UpdateEffect::Install(v) => {
                        prop_assert!(yes, "installed {v} without a yes");
                        prop_assert_eq!(asked.take(), Some(v));
                    }
                    UpdateEffect::Check => {}
                }
            }
            flow = next;
        }
    }

    /// With updates off, only a manual "Check for updates" reaches the network.
    #[test]
    fn no_automatic_check_while_updates_are_off(
        events in prop::collection::vec(arb_event(), 0..200),
    ) {
        let mut flow = UpdateFlow::new(false);
        for event in events {
            let was_on = flow.enabled();
            let manual = event == UpdateEvent::CheckRequested(Check::Manual);
            let (next, effects) = flow.step(event);
            if effects.contains(&UpdateEffect::Check) {
                prop_assert!(was_on || manual, "checked while updates were off");
            }
            flow = next;
        }
    }
}

fn run(flow: &mut UpdateFlow, event: UpdateEvent) -> Vec<UpdateEffect> {
    let (next, effects) = flow.step(event);
    *flow = next;
    effects
}

#[test]
fn automatic_check_runs_when_updates_are_on() {
    let mut flow = UpdateFlow::new(true);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![UpdateEffect::Check]
    );
}

#[test]
fn automatic_check_does_nothing_when_updates_are_off() {
    let mut flow = UpdateFlow::new(false);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![]
    );
}

#[test]
fn check_now_from_the_menu_runs_even_when_updates_are_off() {
    let mut flow = UpdateFlow::new(false);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Manual)),
        vec![UpdateEffect::Check]
    );
}

#[test]
fn a_found_update_is_offered_and_installed_only_after_yes() {
    let mut flow = UpdateFlow::new(true);
    run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic));
    assert_eq!(
        run(&mut flow, UpdateEvent::Found("0.2.0".into())),
        vec![UpdateEffect::Ask("0.2.0".into())]
    );
    assert_eq!(
        run(&mut flow, UpdateEvent::Answered { install: true }),
        vec![UpdateEffect::Install("0.2.0".into())]
    );
}

#[test]
fn saying_no_installs_nothing_and_allows_a_later_check() {
    let mut flow = UpdateFlow::new(true);
    run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic));
    run(&mut flow, UpdateEvent::Found("0.2.0".into()));
    assert_eq!(
        run(&mut flow, UpdateEvent::Answered { install: false }),
        vec![]
    );
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![UpdateEffect::Check]
    );
}

#[test]
fn only_one_check_runs_at_a_time() {
    let mut flow = UpdateFlow::new(true);
    run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic));
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Manual)),
        vec![]
    );
    run(&mut flow, UpdateEvent::NothingNew);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Manual)),
        vec![UpdateEffect::Check]
    );
}

#[test]
fn a_failed_check_or_install_returns_to_idle() {
    let mut flow = UpdateFlow::new(true);
    run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic));
    run(&mut flow, UpdateEvent::Failed);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![UpdateEffect::Check]
    );
    run(&mut flow, UpdateEvent::Found("0.2.0".into()));
    run(&mut flow, UpdateEvent::Answered { install: true });
    run(&mut flow, UpdateEvent::Failed);
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![UpdateEffect::Check]
    );
}

#[test]
fn turning_updates_off_stops_automatic_checks() {
    let mut flow = UpdateFlow::new(true);
    assert!(flow.enabled());
    run(&mut flow, UpdateEvent::SetEnabled(false));
    assert!(!flow.enabled());
    assert_eq!(
        run(&mut flow, UpdateEvent::CheckRequested(Check::Automatic)),
        vec![]
    );
}
