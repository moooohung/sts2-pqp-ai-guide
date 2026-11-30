use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_modifying_card_play_count: Some(|combat, p, owner, k| {
        if combat.powers[p as usize].amount > 0
            && combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Attack
        {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
            }
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    modify_card_play_count: Some(|combat, p, owner, k, count| {
        if combat.powers[p as usize].amount > 0
            && combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Attack
        {
            count + 1
        } else {
            count
        }
    }),
    ..DEFAULT
};
