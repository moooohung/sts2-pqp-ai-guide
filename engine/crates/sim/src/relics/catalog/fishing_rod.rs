use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterCombatEnd => {
            if combat.run.room_type != RoomType::Monster {
                return;
            }
            combat.run.relics[r].counter += 1;
            if combat.run.relics[r].counter % 3 == 0 {
                // FishingRod.cs AfterCombatEnd upgrades one Owner Deck card.
                let mut options = Vec::new();
                for i in 0..combat.relic_owner_deck(owner).len() {
                    if combat.relic_owner_deck_card_upgradable(owner, i) { options.push(i); }
                }
                if !options.is_empty() {
                    // FishingRod.cs:50: owner NonCombatGeneration (0.113.0).
                    let Some(rng) = combat.non_combat_generation_rng(owner) else {
                        combat.unported("owner NonCombatGeneration stream not supplied");
                        return;
                    };
                    let i = options[rng.choice_index(options.len())];
                    combat.relic_owner_upgrade_deck_card(owner, i);
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
