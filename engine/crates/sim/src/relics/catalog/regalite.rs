use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/Regalite.cs:37,47: generation, not entering combat.
    mask: Mask::only(&[Hook::AfterCardGeneratedForCombat, Hook::BeforeSideTurnStart, Hook::AfterCombatEnd]),
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            // Models/Relics/Regalite.cs:47: participating Owner's turn.
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        Hook::AfterCardGeneratedForCombat => {
            // Models/Relics/Regalite.cs:37: creator == Owner, NOT card.Owner.
            if let Ev::Generated { creator: Some(creator), .. } = ev
                && creator == owner && !combat.run.relics[r].flag1 {
                combat.run.relics[r].flag1 = true;
                combat.relic_gain_block_for_owner(owner, 4);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
