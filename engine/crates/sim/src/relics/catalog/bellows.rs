use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // Bellows.cs AfterPlayerTurnStart: player == Owner, TurnNumber <= 1.
        Hook::AfterPlayerTurnStart if combat.players[owner].turn_number <= 1 => {
            let hand = combat.players[owner].hand.clone();
            for k in hand {
                combat.relic_upgrade_card(k);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
