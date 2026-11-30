use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    force_turn_end: true,
    after_turn_end: Some(|combat, p, owner, side| {
        if side == combat.cr(owner).side {combat.powers[p as usize].vars[0]=0;}
    }),
    ..DEFAULT
};
