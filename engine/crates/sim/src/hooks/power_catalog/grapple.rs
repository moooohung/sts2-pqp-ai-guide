use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_block_gained: Some(|combat, p, owner, creature, amount| {
        if amount > 0 && combat.powers[p as usize].applier == Some(creature) {
            let damage = combat.powers[p as usize].amount;
            combat.deal_damage(Some(owner), owner, damage, Props::UNPOWERED);
        }
    }),
    // Rust stores Grapple's applier on the primary power. In solo play every stack comes
    // from the same Ironclad, so no per-applier instance list is needed.
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {}),
    after_turn_end: Some(|combat, p, _, _| {
        let amount = combat.powers[p as usize].amount;
        combat.powers[p as usize].amount = 0;
    }),
    ..DEFAULT
};
