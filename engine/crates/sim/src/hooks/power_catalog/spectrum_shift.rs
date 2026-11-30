use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_hand_draw: Some(|c, p, owner, _| {
        let amount = c.powers[p as usize].amount;
        if c.cr(owner).is_player && amount > 0 {
            for card in c.generate_colorless(owner, amount as usize) {
                c.add_generated_card(card, PileKind::Hand, PilePos::Bottom, true);
            }
        }
    }),
    ..OWNER_HAND_DRAW
};
