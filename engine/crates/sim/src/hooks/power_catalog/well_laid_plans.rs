use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    should_flush: Some(|c, owner| c != owner),
    ..DEFAULT
};
