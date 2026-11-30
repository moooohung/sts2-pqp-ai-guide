use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // BurstPower.AfterModifyingCardPlayCount -> PowerCmd.Decrement.
    after_modifying_card_play_count: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Skill
            && combat.pw_amount(p) > 0
        {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.pw_amount(p)<=0 {combat.remove_power(owner,p);}
        }
    }),
    // turn_effects.py:337-339, remaining_a.py:760-762, remaining_c.py:585-587
    character_after_turn_end: Some(|combat, p, owner, side| {
        let own_side = side == combat.cr(owner).side;
        // BurstPower.AfterSideTurnEnd removes the instance, including
        // unspent charges, rather than leaving a zero-amount listener.
        if own_side { combat.remove_power(owner,p); }
    }),
    // powers/turn_effects.py:321-330
    modify_card_play_count: Some(|combat, p, owner, k, count| {
        if combat.pw_amount(p) > 0
            && combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Skill
        {
            count + 1
        } else {
            count
        }
    }),
    ..DEFAULT
};
