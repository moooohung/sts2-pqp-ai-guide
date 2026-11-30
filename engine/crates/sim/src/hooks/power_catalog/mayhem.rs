use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    auto_pre_play: Some(|combat, p, owner, ev| {
        if matches!(ev, Ev::Creature(player) if player == owner) {
            combat.auto_play_from_draw(owner, combat.powers[p as usize].amount.max(0) as usize, false);
        }
    }),
    ..DEFAULT
};
