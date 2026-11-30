use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeTurnEnd if ev.is_player_side() => {
            // Models/Relics/PaelsTears.cs:38: participating Owner's energy,
            // not the local player's. relic_event's participant guard applies.
            combat.run.relics[r].flag1 = combat.players[owner].energy > 0;
        },
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.run.relics[r].flag1 => {
            // Models/Relics/PaelsTears.cs:48: grant only to participating Owner.
            combat.relic_gain_energy_for_owner(owner, 2);
        },
        // Models/Relics/PaelsTears.cs:57: combat-local latch never persists.
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
