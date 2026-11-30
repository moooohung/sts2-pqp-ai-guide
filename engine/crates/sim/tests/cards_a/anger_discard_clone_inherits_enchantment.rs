use super::*;
use sts2_sim::identity::EnchantmentId;

#[test]
fn anger_discard_clone_inherits_enchantment() {
    let mut c = battle();
    let anger = c.new_card(0, CardId::Anger, false).unwrap();
    c.cards[anger as usize].enchantments.push((EnchantmentId::Clone, 1));
    c.players[0].hand.push(anger);
    assert!(c.play_card(0, 0, Some(0)));
    assert_eq!(c.fault, None);
    let copy = c.players[0].discard.iter().copied().find(|&q| q != anger && c.cards[q as usize].id == CardId::Anger).unwrap();
    assert_eq!(c.cards[copy as usize].enchantments.as_slice(), &[(EnchantmentId::Clone, 1)]);
}
