use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        Hook::AfterCombatEnd => {
            // Models/Relics/WongosMysteryTicket.cs:72: counter increments;
            // GaveRelic disables the model in the separate reward layer.
            combat.run.relics[r].counter += 1;
        },
        _ => {},
    },
    ..DEFAULT
};
