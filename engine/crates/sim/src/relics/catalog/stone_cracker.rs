use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => combat.relic_stone_cracker(owner),
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_stone_cracker(&mut self, owner: CId) {
        // StoneCracker.AfterRoomEntered(CombatRoom): upgradable cards in Owner's
        // Draw, StableShuffle(CombatCardSelection), upgrade the first two.
        // is_card_upgradable builds the upgraded template: one instance id per non-upgraded card.
        let mut candidates: Vec<KRef> = Vec::new();
        for i in 0..self.players[owner].draw.len() {
            let k = self.players[owner].draw[i];
            if self.cards[k as usize].upgraded {
                continue;
            }
            self.run.new_card_id();
            if Card::from_factory(self.cards[k as usize].id, true, 0).is_some_and(|c| c.upgraded) {
                candidates.push(k);
            }
        }
        self.dotnet_sort_combat_cards(&mut candidates);
        self.run.rngs.combat_card_selection.shuffle(&mut candidates);
        for k in candidates.into_iter().take(2) {
            self.relic_upgrade_card(k);
        }
    }
}
