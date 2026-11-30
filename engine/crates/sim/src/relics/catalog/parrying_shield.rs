use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        // ParryingShield.cs AfterSideTurnEnd: participating owner's block.
        Hook::AfterTurnEnd if ev.is_player_side() && combat.cr(owner).block >= 10 => {
            if let Some(target) = combat.relic_random_enemy() {
                combat.plain_damage(Some(owner), target, 6, Props::UNPOWERED, None);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
