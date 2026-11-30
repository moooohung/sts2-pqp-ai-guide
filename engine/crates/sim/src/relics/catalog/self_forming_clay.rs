use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterDamageReceived => {
            // SelfFormingClay.cs: in-progress positive UnblockedDamage to Owner.
            if let Ev::Damage { target, amount, .. } = ev && !combat.is_over && target == owner && amount > 0 {
                combat.apply_relic_power(owner, PowerId::SelfFormingClay, 3, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
