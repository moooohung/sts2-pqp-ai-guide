use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterCombatVictory if combat.run.room_type == RoomType::Elite => {
            // Models/Relics/WarHammer.cs:19: Owner's upgradable deck,
            // stable-sort then shared Niche RNG shuffle, upgrade up to four.
            combat.relic_upgrade_random_deck_cards(owner, 4);
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_upgrade_random_deck_cards(&mut self, owner: CId, count: usize) {
        let mut candidates: Vec<KRef> = Vec::new();
        for i in 0..self.relic_owner_deck(owner).len() {
            if self.relic_owner_deck_card_upgradable(owner, i) {
                candidates.push(i as KRef);
            }
        }
        crate::flow::dotnet_sort_cards(&mut candidates, self.relic_owner_deck(owner));
        // WarHammer.cs:23: owner NonCombatGeneration (0.113.0).
        let Some(rng) = self.non_combat_generation_rng(owner) else {
            self.unported("owner NonCombatGeneration stream not supplied");
            return;
        };
        rng.shuffle(&mut candidates);
        for i in candidates.into_iter().take(count) {
            self.relic_owner_upgrade_deck_card(owner, i as usize);
        }
    }
}
