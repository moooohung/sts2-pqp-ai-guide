use sts2_sim::{
    character::Character,
    combat::Combat,
    run::{RunManager, RunOptions},
    tables::{card_info, CardId, CardRarity, CardType, CSHARP_TRANSFORMS},
};

fn combat() -> Combat {
    Combat::new(RunManager::new(1, RunOptions::default()).run_ctx().clone(), 1)
}

/// CardFactory.GetDistinctForCombat -> TakeRandom -> UnstableShuffle seeds a child
/// before Take(count), even for an empty pool or zero requested cards (0.113.0).
#[test]
fn distinct_generation_always_consumes_the_shuffle_seed() {
    for (pool, count) in [(&[][..], 3), (&[CardId::StrikeIronclad][..], 0)] {
        let mut c = combat();
        let before = c.run.rngs.combat_card_generation.counter;
        let cards = c.generate_pool_cards(0, pool, count, true);
        assert!(cards.is_empty());
        assert_eq!(c.run.rngs.combat_card_generation.counter, before + 1);
        assert!(c.fault.is_none());
    }
}

/// The a6cc282c STRIKE_* transform audit is exactly the combat-eligible character
/// pool (basic Strike is not eligible). Exhaust every candidate, so a seeded sample
/// cannot miss absent multiplayer-only cards.
#[test]
fn multiplayer_generation_preserves_every_audited_character_candidate() {
    for character in Character::ALL {
        for kind in [None, Some(CardType::Skill), Some(CardType::Power)] {
            for rarity in [None, Some(CardRarity::Common)] {
                let mut c = combat();
                let owner = c.add_player(50, 50, 3, 0, &[]);
                c.set_character_pool(owner, character).unwrap();
                let strike = format!("STRIKE_{}", character.name());
                let names = CSHARP_TRANSFORMS.iter()
                    .find(|(mp, name, _)| *mp && *name == strike).unwrap().2;
                let mut expected: Vec<_> = names.iter().copied().filter(|name| {
                    let info = CardId::ALL.into_iter().filter_map(|id| card_info(id, false))
                        .find(|info| info.entry == *name).unwrap();
                    kind.is_none_or(|k| info.card_type == k) && rarity.is_none_or(|r| info.rarity == r)
                }).collect();
                let cards = c.generate_character_cards(owner, kind, rarity, 128, true);
                let mut actual: Vec<_> = cards.iter().map(|&k| {
                    assert_eq!(c.cards[k as usize].owner, owner);
                    card_info(c.cards[k as usize].id, false).unwrap().entry
                }).collect();
                expected.sort();
                actual.sort();
                assert_eq!(actual, expected, "{character:?} {kind:?} {rarity:?}");
                assert!(c.fault.is_none());
            }
        }
    }
}
