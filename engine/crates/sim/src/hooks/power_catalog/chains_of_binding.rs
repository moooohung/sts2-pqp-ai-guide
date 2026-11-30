use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    allows_play,
    before_card_played: Some(|combat, _, owner, k| {
        // powers/remaining_a.py:517-527.
        if !combat.cards[k as usize].cv.is_clone
            && combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].bound
        {
            combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 1, 1);
        }
    }),
    before_side_turn_start: Some(|combat, _, owner, side| {
        if side == combat.cr(owner).side {
            combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 0, 0);
            combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 1, 0);
        }
    }),
    before_turn_end: Some(|combat, _, owner, _| {
        // powers/remaining_a.py:493-508.
        combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 0, 0);
        combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 1, 0);
        for k in combat.pile_cards(owner) {
            if combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].cv.affliction == Some(CardAffliction::Bound)
            {
                combat.cards[k as usize].cv.affliction = None;
                combat.cards[k as usize].cv.affliction_amount = 0;
                combat.cards[k as usize].bound = false;
            }
        }
    }),
    on_card_drawn: Some(|combat, p, owner, k| {
        // powers/remaining_a.py:482-492.
        if combat.cards[k as usize].owner != owner || combat.side != combat.cr(owner).side {
            return;
        }
        let count = combat.power_private_int(owner, PowerId::ChainsOfBinding, 0);
        if count >= combat.powers[p as usize].amount {
            return;
        }
        let card = &mut combat.cards[k as usize];
        if card.cv.affliction.is_some() || card.bound {
            return;
        }
        card.cv.affliction = Some(CardAffliction::Bound);
        card.cv.affliction_amount = 0;
        card.bound = true;
        combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 0, count + 1);
    }),
    on_removed: Some(|combat, _, owner| {
        combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 0, 0);
        combat.set_power_private_int(owner, PowerId::ChainsOfBinding, 1, 0);
    }),
    ..DEFAULT
};

pub(super) fn allows_play(c: &Combat, _: PRef, owner: CId, k: KRef) -> bool {
    !c.cards[k as usize].bound || c.power_private_int(owner, PowerId::ChainsOfBinding, 1) == 0
}
