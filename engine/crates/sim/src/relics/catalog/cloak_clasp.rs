use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeTurnEnd if ev.is_player_side() => {
            // CloakClasp.BeforeSideTurnEnd reads Owner's Hand pile.
            let n = combat.players[owner].hand.len() as i32;
            if n > 0 {
                combat.relic_gain_block_for_owner(owner, n);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
