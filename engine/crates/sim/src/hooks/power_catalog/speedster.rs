use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_c.py:950-966
    on_card_drawn: Some(|combat, p, owner, k| {
        let amount = combat.pw_amount(p);
        if combat.drawing_from_hand
            || combat.cards[k as usize].owner != owner
            || combat.side != combat.cr(owner).side
        {
            return;
        }
        for e in combat.hittable_enemies() {
            combat.deal_damage(Some(owner), e, amount, Props::UNPOWERED);
        }
    }),
    ..DEFAULT
};
