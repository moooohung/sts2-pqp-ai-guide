use super::*;
use crate::run::{RunManager, RunOptions};

#[test]
fn first_strength_gain_is_selected_by_inventory_order_not_relic_id() {
    use crate::relic::Relic;
    // Ruined Helmet doubles one gain. Girya has been lifted three times; Vajra grants one.
    for (first, second, expected) in [
        (RelicId::Girya, RelicId::Vajra, 7),
        (RelicId::Vajra, RelicId::Girya, 5),
    ] {
        let mut c = super::engine_tests::combat();
        let owner = 2;
        for id in [first, RelicId::RuinedHelmet, second] {
            let mut relic = Relic::new(id);
            relic.owner = owner;
            if id == RelicId::Girya { relic.counter = 3; }
            c.run.relics.push(relic);
        }
        c.fire_before_combat_start();
        assert_eq!(c.power_amount(owner, PowerId::Strength), expected);
        assert_eq!(c.fault, None);
    }
}

#[test]
fn hand_draw_modifiers_clamp_at_their_position_in_application_order() {
    let owner = 1;
    for (powers, expected) in [
        ([PowerId::MindRot, PowerId::Clarity], 1),
        ([PowerId::Clarity, PowerId::MindRot], 0),
    ] {
        let mut c = super::engine_tests::combat();
        for power in powers {
            let amount = if power == PowerId::MindRot { 3 } else { 1 };
            c.apply_power_to(owner, power, amount, Some(owner)).unwrap();
        }
        assert_eq!(c.modify_hand_draw(1, owner), expected);
        assert_eq!(c.fault, None);
    }
}

#[test]
fn instanced_listeners_interleave_with_other_classes_in_application_order() {
    let run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    let mut c = Combat::new(run, 1);
    let first = c.apply_power_to(0, PowerId::Cacophony, 66, Some(0)).unwrap();
    let second = c.apply_power_to(0, PowerId::Cacophony, 99, Some(0)).unwrap();
    let other = c.apply_power_to(0, PowerId::Pagestorm, 1, Some(0)).unwrap();
    assert_eq!(c.listeners_of(0, Hook::OnCardDrawn).as_slice(), &[first, second, other]);
    c.remove_power(0, first);
    assert_eq!(c.listeners_of(0, Hook::OnCardDrawn).as_slice(), &[second, other]);
    assert_eq!(c.fault, None);
}

#[test]
fn removing_primary_instance_does_not_move_promoted_instance_before_older_power() {
    let run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    let mut c = Combat::new(run, 1);
    let first = c.apply_power_to(0, PowerId::Cacophony, 66, Some(0)).unwrap();
    let other = c.apply_power_to(0, PowerId::Pagestorm, 1, Some(0)).unwrap();
    let second = c.apply_power_to(0, PowerId::Cacophony, 99, Some(0)).unwrap();
    c.remove_power(0, first);
    assert!(c.creatures[0].extra.is_empty());
    assert_eq!(c.creatures[0].power_list().as_slice(), &[other, second]);
    assert_eq!(c.listeners_of(0, Hook::OnCardDrawn).as_slice(), &[other, second]);
}
