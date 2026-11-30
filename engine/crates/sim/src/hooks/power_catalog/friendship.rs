use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/DemesnePower.ModifyMaxEnergy.
    max_energy: Some(|combat, p, energy| energy + combat.powers[p as usize].amount),
    ..DEFAULT
};
