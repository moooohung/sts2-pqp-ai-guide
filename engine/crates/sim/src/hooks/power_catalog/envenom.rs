use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_given: Some(families::envenom_after_damage_given),
    ..DEFAULT
};
