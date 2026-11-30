use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, _, _| combat.powers[p as usize].vars[0] += 1),
    // SlowPower.AfterSideTurnStart resets only when Owner participates;
    // player-only extra turns must not reset an enemy's accumulated Slow.
    after_side_turn_start: Some(|combat, p, owner, side| {
        if combat.cr(owner).side == side { combat.powers[p as usize].vars[0] = 0; }
    }),
    damage_multiplicative: Some(|combat, p, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() {
            1.0 + 0.1 * combat.powers[p as usize].vars[0] as f64
        } else {
            1.0
        }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
