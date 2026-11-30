use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    discard: |combat, owner| {
        if let Some(target) = combat.relic_random_enemy() {
            combat.deal_damage(Some(owner), target, 3, Props::UNPOWERED);
        }
    },
    ..DEFAULT
};
