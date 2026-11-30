use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    clear_block: Some(|owner, target| owner != target),
    ..DEFAULT
};
