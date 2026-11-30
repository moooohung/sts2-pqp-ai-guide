use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        // FakeHappyFlower.cs (0.114.0): the Happy Flower timing with a 5-turn cycle.
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            let relic = &mut combat.run.relics[r];
            relic.counter = (relic.counter + 1) % 5;
            relic.flag1 = relic.counter == 0;
        },
        Hook::AfterPlayerTurnStartEarly if combat.run.relics[r].flag1 => {
            combat.run.relics[r].flag1 = false;
            combat.relic_gain_energy_for_owner(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
