use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        Hook::AfterCombatEnd => {
            // Models/Relics/PumpkinCandle.cs:71: saved owner KindleCount,
            // clamped at zero; the setter disables the exhausted candle.
            combat.run.relics[r].counter = (combat.run.relics[r].counter - 1).max(0);
            if combat.run.relics[r].counter <= 0 {
                combat.run.relics[r].enabled = false;
            }
        },
        _ => {},
    },
    // Models/Relics/PumpkinCandle.cs:58: owner guard above; positive KindleCount.
    max_energy: |combat, r, _, energy| if combat.run.relics[r].counter > 0 { energy + 1 } else { energy },
    ..DEFAULT
};
