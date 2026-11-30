use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/card_play_effects.py:237-242
    after_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        let amount = combat.power_card_amount_take(owner, id, k);
        if amount > 0 {
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    before_card_played: Some(families::afterimage_before_card_played),
    ..DEFAULT
};
