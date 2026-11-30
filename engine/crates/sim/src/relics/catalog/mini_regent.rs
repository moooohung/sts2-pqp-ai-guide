use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::OnStarsSpent => {
            // Models/Relics/MiniRegent.cs AfterStarsSpent: first Owner spend.
            if let Ev::Stars { owner: spender, .. } = ev
                && spender == owner && !combat.run.relics[r].flag1 {
                combat.run.relics[r].flag1 = true;
                combat.apply_relic_power(owner, PowerId::Strength, 1, Some(owner));
            }
        },
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
