use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterCardExhausted => {
            // Models/Relics/BurningSticks.cs:44-53: first Owner Skill only.
            if let Ev::Card(k) = ev
                && !combat.run.relics[r].flag1
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Skill
            {
                combat.run.relics[r].flag1 = true;
                let mut clone = combat.create_clone(k);
                clone.owner = owner;
                let clone_ref = combat.cards.len() as KRef;
                combat.cards.push(clone);
                if combat.players[owner].hand.len() < MAX_HAND_SIZE {
                    combat.players[owner].hand.push(clone_ref);
                } else {
                    combat.players[owner].discard.push(clone_ref);
                }
                combat.fire_after_card_changed_piles(clone_ref, PileKind::None, None);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
