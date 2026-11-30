use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_modifying_card_play_count: Some(|combat, p, owner, k| {
        if combat.powers[p as usize].amount > 0 && combat.cards[k as usize].owner == owner {
            combat.creature_apply_power(
                owner,
                PowerId::Duplication,
                -1,
                Some(owner),
                None,
                false,
                false,
            );
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    modify_card_play_count: Some(|combat, p, owner, k, count| {
        if combat.powers[p as usize].amount > 0 && combat.cards[k as usize].owner == owner {
            count + 1
        } else {
            count
        }
    }),
    ..DEFAULT
};
