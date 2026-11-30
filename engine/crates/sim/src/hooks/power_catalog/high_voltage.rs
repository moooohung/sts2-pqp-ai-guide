use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# HighVoltagePower.AfterSideTurnEnd: Amount Strength at its owner's side turn end.
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.creature_apply_power(owner, PowerId::Strength, amount, Some(owner), None, false, false);
        }
    }),
    ..DEFAULT
};
