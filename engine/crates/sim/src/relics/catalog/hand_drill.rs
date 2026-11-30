use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterDamageGiven => {
            // HandDrill.AfterBlockBroken: Owner or Owner's pet broke
            // any non-player's block. There is no attack/card requirement.
            if let Ev::Damage { target, dealer, was_block_broken: true, .. } = ev
                && dealer.is_some_and(|d| d == owner || combat.cr(d).pet_owner == Some(owner))
                && !combat.cr(target).is_player
            {
                combat.apply_relic_power(target, PowerId::Vulnerable, 2, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
