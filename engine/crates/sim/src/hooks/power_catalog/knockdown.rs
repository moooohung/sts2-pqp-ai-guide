use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    character_after_turn_end: Some(families::flanking_character_after_turn_end),
    damage_multiplicative: Some(families::flanking_damage_multiplicative),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
