use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterCombatEnd => {
            // Models/Relics/ToyBox.cs:99: Owner's first unmelted wax relic,
            // every three combats until 15; never melt a teammate's relic.
            if combat.run.relics[r].counter >= 15 { return; }
            combat.run.relics[r].counter += 1;
            if combat.run.relics[r].counter % 3 == 0 && combat.run.relics[r].counter <= 15 {
                // relic fire: relics/shop_event.py:3588-3593
                if let Some(wax) = (0..combat.run.relics.len()).find(|&i| {
                    combat.run.relics[i].owner == owner
                        && combat.run.relics[i].is_wax && !combat.run.relics[i].is_melted
                }) {
                    combat.run.relics[wax].is_melted = true;
                    combat.run.relics[wax].enabled = false;
                }
            }
            if combat.run.relics[r].counter >= 15 {
                combat.run.relics[r].enabled = false;
            }
        },
        _ => {},
    },
    ..DEFAULT
};
