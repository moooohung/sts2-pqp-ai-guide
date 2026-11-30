use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeTurnEndVeryEarly if ev.is_player_side() => {
            // Orichalcum.cs:38-50 latches at the very-early tier. Do not
            // recheck block after intervening end-turn listeners.
            if combat.cr(owner).block == 0 { combat.run.relics[r].flag1 = true; }
        },
        Hook::BeforeTurnEnd if combat.run.relics[r].flag1 => {
            combat.run.relics[r].flag1 = false;
            combat.relic_gain_block_for_owner(owner, 6);
        },
        // Orichalcum.cs BeforeSideTurnStart: only participating Owner resets.
        Hook::BeforeSideTurnStart if ev.is_player_side() => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
