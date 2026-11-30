use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Dexterity),
    after_power_amount_changed: Some(families::fade_after_power_amount_changed),
    character_after_turn_end: Some(families::fade_character_after_turn_end),
    ..DEFAULT
};
