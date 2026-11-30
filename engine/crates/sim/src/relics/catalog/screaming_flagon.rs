use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeTurnEnd if ev.is_player_side() && combat.players[owner].hand.is_empty() => {
            // ScreamingFlagon.cs:21-27: Owner's hand, unpowered AOE with
            // Owner as dealer and no cardSource (even in nested dispatch).
            let active = combat.active_card.take();
            combat.relic_damage_all_enemies_for_player(owner, 20);
            combat.active_card = active;
        },
        _ => {},
    },
    ..DEFAULT
};
