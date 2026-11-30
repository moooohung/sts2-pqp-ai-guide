use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# SelfFormingClayPower.AfterBlockCleared.
    after_block_cleared: Some(|combat, p, owner, creature| {
        if creature == owner {
            let amount = combat.powers[p as usize].amount;
            combat.power_gain_unpowered_block(owner, amount);
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
