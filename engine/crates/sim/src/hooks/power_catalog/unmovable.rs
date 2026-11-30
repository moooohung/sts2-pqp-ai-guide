use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    block_multiplicative: Some(|combat, p, owner, target, props, card, _| {
        if combat.cr(target).side == Side::Enemy || !props.is_card_or_monster_move() {
            return 1.0;
        }
        if card.is_some_and(|k| combat.cards[k as usize].owner != owner) {
            return 1.0;
        }
        let exclude = combat.card_play_token(card);
        let count = combat
            .hist
            .block_this_turn
            .iter()
            .filter_map(|ev| {
                (ev.play_owner == Some(owner)
                    && ev.props.is_card_or_monster_move()
                    && ev.play_token != exclude)
                    .then_some(ev.play_token)
                    .flatten()
            })
            .collect::<std::collections::BTreeSet<_>>()
            .len() as i32;
        if count < combat.powers[p as usize].amount {
            2.0
        } else {
            1.0
        }
    }),
    ..DEFAULT
};
