use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            // DemonTongue.cs BeforeSideTurnStart resets only participating Owner.
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterDamageReceived => {
            // DemonTongue.cs AfterDamageReceived: first positive UnblockedDamage
            // to Owner during Owner's side; set latch before Heal's HP callbacks.
            if let Ev::Damage { target, amount, .. } = ev
                && target == owner
                && amount > 0
                && combat.side == combat.cr(owner).side
                && !combat.run.relics[r].flag1
            {
                combat.run.relics[r].flag1 = true;
                combat.heal(owner, amount);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
