use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    character_after_turn_end: Some(families::covered_character_after_turn_end),
    damage_multiplicative: Some(|combat, p, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() {
            (combat.powers[p as usize].vars[0].count_ones() + 1) as f64
        } else { 1.0 }
    }),
    on_removed: Some(families::intercept_on_removed),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
