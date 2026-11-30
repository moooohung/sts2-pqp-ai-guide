use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeTurnEndVeryEarly if ev.is_player_side() => {
            // Models/Relics/FakeOrichalcum.cs BeforeSideTurnEndVeryEarly:
            // latch Owner's zero block before other end-turn block gains.
            if combat.cr(owner).block == 0 { combat.run.relics[r].flag1 = true; }
        },
        Hook::BeforeTurnEnd if combat.run.relics[r].flag1 => {
            combat.run.relics[r].flag1 = false;
            combat.relic_gain_block_for_owner(owner, 3);
        },
        Hook::BeforeSideTurnStart if ev.is_player_side() => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
