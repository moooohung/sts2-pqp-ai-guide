use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // TungstenRod.cs ModifyHpLostAfterOsty. hooks.rs invokes this after
    // Osty's interception and before the later HP-loss power modifiers.
    hp_lost: |_, _, owner, amount, target| if target == owner { (amount - 1).max(0) } else { amount },
    ..DEFAULT
};
