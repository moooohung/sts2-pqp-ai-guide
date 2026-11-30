use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    choice: Some(take_generated_card),
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterPlayerTurnStart if combat.round == 1 && !combat.run.relics[r].flag1 => {
            let generated = combat.generate_character_cards(owner,None, None, 5, true);
            if !generated.is_empty() {
                for &g in &generated {
                    combat.cards[g as usize].keywords |= KW_RETAIN;
                }
                combat.run.relics[r].flag1 = true;
                let resolver = Combat::relic_choice_resolver(RelicId::ChoicesParadox, owner);
                combat.request_card_choice_for_player(owner, &generated, PileKind::None, resolver, false);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
