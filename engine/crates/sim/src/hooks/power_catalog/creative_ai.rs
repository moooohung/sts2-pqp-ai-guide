use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_hand_draw: Some(|c, p, owner, _| {
        if c.cr(owner).is_player {
            // Each stack samples the owner's unlocked pool separately.
            for _ in 0..c.powers[p as usize].amount.max(0) {
                for card in c.generate_unlocked_owner_cards(owner, Some(CardType::Power), 1) {
                    c.add_generated_card(card, PileKind::Hand, PilePos::Bottom, true);
                }
            }
        }
    }),
    ..OWNER_HAND_DRAW
};
