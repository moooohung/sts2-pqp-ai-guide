use super::*;

#[test]
fn knife_trap_records_the_exhausted_shiv_as_a_play() {
    for upgraded in [false, true] {
        let mut c = battle();
        let trap = c.new_card(0, CardId::KnifeTrap, upgraded).unwrap();
        let shiv = c.new_card(0, CardId::Shiv, false).unwrap();
        c.players[0].hand.push(trap);
        c.players[0].exhaust.push(shiv);
        assert!(c.play_card(0, 0, Some(0)));
        assert_eq!(c.fault, None);
        assert!(c.hist.played_combat.contains(&(0, shiv)), "KnifeTrap.OnPlay awaits AutoPlay for the original exhausted instance");
    }
}
