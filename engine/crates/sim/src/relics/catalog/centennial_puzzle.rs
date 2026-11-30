use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterDamageReceived => {
            // CentennialPuzzle.cs AfterDamageReceived: in-progress Owner,
            // positive UnblockedDamage, three separate Draw commands.
            if let Ev::Damage { target, amount, .. } = ev
                && !combat.is_over && target == owner
                && amount > 0
                && !combat.run.relics[r].flag1
            {
                combat.run.relics[r].flag1 = true;
                // CentennialPuzzle.cs:40-48 awaits three distinct Draws,
                // not a single authorized batch of three cards.
                combat.draw_centennial_batches(owner, 3);
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
