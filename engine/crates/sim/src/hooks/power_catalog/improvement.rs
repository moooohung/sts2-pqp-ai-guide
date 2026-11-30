use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_combat_end: Some(|combat, p, owner| {
        if owner != PLAYER {
            return;
        }
        let amount = combat.powers[p as usize].amount.max(0);
        let mut candidates = Vec::new();
        for i in 0..combat.run.deck.len() {
            if combat.run.is_deck_card_upgradable(i) {
                candidates.push(i);
            }
        }
        for _ in 0..amount {
            if candidates.is_empty() {
                break;
            }
            let pick = combat
                .run
                .rngs
                .combat_card_selection
                .choice_index(candidates.len());
            let deck_index = candidates.remove(pick);
            combat.run.upgrade_deck_card(deck_index);
        }
    }),
    ..DEFAULT
};
