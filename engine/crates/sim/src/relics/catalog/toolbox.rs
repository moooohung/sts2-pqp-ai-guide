use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    choice: Some(take_generated_card),
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
        },
        Hook::BeforeHandDraw if combat.round == 1 && !combat.run.relics[r].flag1 => {
            let generated = combat.relic_generate_colorless_cards(owner, 3);
            if !generated.is_empty() {
                combat.run.relics[r].flag1 = true;
                let resolver = Combat::relic_choice_resolver(RelicId::Toolbox, owner);
                combat.request_card_choice_for_player(owner, &generated, PileKind::None, resolver, false);
            }
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    /// Toolbox.BeforeHandDraw: the colorless pool under `RunState.CardMultiplayerConstraint`.
    pub(crate) fn relic_generate_colorless_cards(&mut self, owner: CId, count: usize) -> SmallVec<[KRef; 10]> {
        let Some(pool) = crate::cardgen::character_pool(crate::character::CardPool::Colorless, self.players.len() > 1, None, None) else {
            self.unported("Toolbox colorless card pool");
            return SmallVec::new();
        };
        self.generate_pool_cards(owner, pool, count, true)
    }
}
