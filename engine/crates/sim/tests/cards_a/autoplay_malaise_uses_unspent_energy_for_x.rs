use super::*;
use sts2_sim::tables::PowerId;

#[test]
fn autoplay_malaise_uses_unspent_energy_for_x() {
    let mut c = battle();
    let t = c.enemies[0];
    let k = c.new_card(0, CardId::Malaise, false).unwrap();
    c.players[0].draw.push(k);
    assert!(c.auto_play_card(k, Some(t), false));
    assert_eq!(c.fault, None);
    assert_eq!(c.players[0].energy, 3);
    assert_eq!(c.power_amount(t, PowerId::Weak), 3);
}
