use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::OnStarsSpent => {
            // Models/Relics/GalacticDust.cs AfterStarsSpent: cumulative
            // remainder survives turns/combats; one spend can cross many tens.
            if let Ev::Stars { owner: spender, amount } = ev && spender == owner {
                combat.run.relics[r].counter += amount;
                let blocks = combat.run.relics[r].counter / 10;
                if blocks > 0 {
                    combat.relic_gain_block_for_owner(owner, blocks * 10);
                    combat.run.relics[r].counter %= 10;
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
