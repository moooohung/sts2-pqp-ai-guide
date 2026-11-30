use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => combat.run.relics[r].flag1 = false,
        Hook::AfterDamageReceived => {
            // Models/Relics/LavaLamp.cs AfterDamageReceived: Owner only,
            // positive unblocked damage, excluding Unblockable HP loss.
            if let Ev::Damage { target, amount, props, .. } = ev
                && target == owner && amount > 0 && !props.has(Props::UNBLOCKABLE)
            {
                combat.run.relics[r].flag1 = true;
            }
        },
        _ => {},
    },
    ..DEFAULT
};
