use super::*;
use sts2_sim::tables::PowerId;

#[test]
fn hand_of_greed_does_not_refuse_nonlethal_reattach_target() {
    let mut c = battle();
    let t = c.enemies[0];
    c.cr_mut(t).max_hp = 100;
    c.cr_mut(t).hp = 100;
    c.apply_power_to(t, PowerId::Reattach, 10, Some(t));
    let k = c.new_card(0, CardId::HandOfGreed, false).unwrap();
    c.players[0].hand.push(k);
    let gold = c.run.gold;
    assert!(c.play_card(0, 0, Some(0)));
    assert_eq!(c.fault, None);
    assert_eq!(c.run.gold, gold);
    assert!(c.cr(t).hp < 100);
}
