use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterEnergyReset if combat.run.relics[r].flag1 => {
            combat.relic_gain_energy_for_owner(owner, 2);
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    ..DEFAULT
};
