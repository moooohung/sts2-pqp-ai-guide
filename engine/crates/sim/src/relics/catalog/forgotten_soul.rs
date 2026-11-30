use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardExhausted => {
            // ForgottenSoul.cs AfterCardExhausted: Owner's exhausted card,
            // one CombatTargets roll, Owner dealer and null card source.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && let Some(target) = combat.relic_random_enemy()
            {
                let active = combat.active_card.take();
                combat.plain_damage(Some(owner), target, 1, Props::UNPOWERED, None);
                combat.active_card = active;
            }
        },
        _ => {},
    },
    ..DEFAULT
};
