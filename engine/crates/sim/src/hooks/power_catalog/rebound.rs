use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_modifying_card_play_result: Some(|combat, p, owner| {
        combat.powers[p as usize].amount -= 1;
        if combat.powers[p as usize].amount <= 0 {
            combat.remove_power(owner, p);
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
        }
    }),
    modify_card_play_result: Some(|combat, _, owner, k, _, pile, pos| {
        let card_owner = combat.cards[k as usize].owner;
        if card_owner == owner && pile == PileKind::Discard {
            (PileKind::Draw, PilePos::Top)
        } else {
            (pile, pos)
        }
    }),
    ..DEFAULT
};
