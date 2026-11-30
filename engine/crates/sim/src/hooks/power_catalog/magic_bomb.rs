use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // No C# AfterPowerAmountChanged override.
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {}),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // MagicBombPower.cs:21-28 is instanced and removes this exact
        // bomb after its owner's side ends, only while its caster lives.
        if side == combat.cr(owner).side
            && combat.powers[p as usize].applier.is_some_and(|a| combat.cr(a).is_alive()) {
            combat.deal_damage(Some(owner), owner, amount, Props::UNPOWERED);
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
