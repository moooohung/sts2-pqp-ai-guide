use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeTurnEnd if ev.is_player_side() => {
            // RippleBasin.cs BeforeSideTurnEnd: CardPlaysFinished this turn
            // must contain no Attack played by Owner (teammates don't count).
            let attacks = combat.hist.played_this_turn.iter().any(|&(actor, k)| {
                actor == owner && combat.cards[k as usize].card_type == CardType::Attack
            });
            if !attacks {
                combat.relic_gain_block_for_owner(owner, 4);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
