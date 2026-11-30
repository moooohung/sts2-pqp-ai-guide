use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            // BeatingRemnant.cs BeforeSideTurnStart: reset participating Owner.
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterDamageReceived => {
            // BeatingRemnant.cs AfterDamageReceived: UnblockedDamage, Owner only.
            if let Ev::Damage { target, amount, .. } = ev && !combat.is_over && target == owner {
                combat.run.relics[r].counter += amount;
            }
        },
        _ => {},
    },
    // BeatingRemnant.cs ModifyHpLostAfterOsty: combat-in-progress owner cap.
    hp_lost: |combat, r, owner, amount, target| if target == owner && !combat.is_over {
        amount.min((20 - combat.run.relics[r].counter).max(0))
    } else { amount },
    ..DEFAULT
};
