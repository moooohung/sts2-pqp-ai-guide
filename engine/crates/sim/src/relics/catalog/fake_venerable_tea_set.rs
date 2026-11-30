use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterEnergyReset if combat.run.relics[r].flag1 => {
            // FakeVenerableTeaSet.cs AfterEnergyReset: Owner only (dispatch
            // guard), consume the saved RestSite flag after gaining one.
            combat.relic_gain_energy_for_owner(owner, 1);
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    ..DEFAULT
};
