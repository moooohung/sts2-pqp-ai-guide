use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/card_play_effects.py:765-771
    after_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner != owner && combat.cards[k as usize].card_type == CardType::Attack {
            let amount = combat.pw_amount(p);
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    ..DEFAULT
};
