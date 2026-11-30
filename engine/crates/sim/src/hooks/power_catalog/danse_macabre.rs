use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // DanseMacabrePower.BeforeCardPlayed / CardEnergyCost.GetResolved:
    // X uses CapturedXValue; ordinary cards use all cost modifiers.
    before_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner {
            let cost = if combat.cards[k as usize].x_cost { combat.cards[k as usize].captured_x }
                else { combat.modified_card_cost(owner, k) };
            if cost >= 2 {
                let gained = combat.power_gain_unpowered_block(owner, combat.pw_amount(p));
                if gained > 0 { combat.record_block_gained_event(owner, Props::UNPOWERED, None); }
            }
        }
    }),
    ..DEFAULT
};
