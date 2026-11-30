use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        if combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Attack
        {
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
