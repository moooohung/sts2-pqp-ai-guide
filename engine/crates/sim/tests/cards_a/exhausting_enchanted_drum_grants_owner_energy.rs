use super::*;
use sts2_sim::identity::EnchantmentId;

#[test]
fn exhausting_enchanted_drum_grants_owner_energy() {
    for (upgraded, gain) in [(false, 2), (true, 3)] {
        let mut c = battle();
        let drum = c.new_card(0, CardId::DrumOfBattleCard, upgraded).unwrap();
        c.cards[drum as usize].enchantments.push((EnchantmentId::Clone, 1));
        c.players[0].exhaust.push(drum);
        c.fire_after_card_exhausted(drum);
        assert_eq!(c.players[0].energy, 3 + gain);
        assert_eq!(c.fault, None);
    }
}
