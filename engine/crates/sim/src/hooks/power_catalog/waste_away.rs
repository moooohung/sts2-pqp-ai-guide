use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    max_energy: Some(|combat, p, energy| energy - combat.powers[p as usize].amount),
    ..DEFAULT
};
