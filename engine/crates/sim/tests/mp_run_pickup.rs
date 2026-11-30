use sts2_sim::{run::{RunManager, RunOptions, mp::{Character, MpRoster, PlayerSpec}}, tables::{CardId, RelicId}};

#[test]
fn whetstone_sorts_mixed_attacks_before_owner_noncombat_generation_shuffle() {
    use sts2_sim::card::Card;
    let specs = [PlayerSpec { net_id: 1, character: Character::Ironclad },
        PlayerSpec { net_id: 2, character: Character::Ironclad }];
    let mut roster = MpRoster::new("73001", &specs).unwrap();
    let player = roster.player_mut(1).unwrap();
    player.deck = [CardId::StrikeIronclad, CardId::PommelStrike, CardId::Clash, CardId::Bash]
        .into_iter().enumerate().map(|(i, id)| {
            let mut card = Card::from_factory(id, false, 100 + i as u32).unwrap();
            card.owner = 1;
            card
        }).collect();
    let mut shared = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    // ListExtensions.cs sorts ModelId entries before StableShuffle. Deliberately
    // reverse entry order in the deck so a deck-order shuffle cannot pass.
    // 0.113.0 Whetstone.cs:19 shuffles on the owner's NonCombatGeneration.
    let mut expected = vec![CardId::Bash, CardId::Clash, CardId::PommelStrike, CardId::StrikeIronclad];
    let mut rng = roster.player(1).unwrap().rngs.non_combat_generation.clone();
    rng.shuffle(&mut expected);
    let shared_rngs = format!("{:?}", shared.rngs);
    let other_rngs = roster.player(0).unwrap().rngs.clone();
    roster.obtain_inventory_relic(&mut shared, 1, RelicId::Whetstone).unwrap();
    for card in &roster.player(1).unwrap().deck {
        assert_eq!(card.upgraded, expected[..2].contains(&card.id));
    }
    assert_eq!(roster.player(1).unwrap().rngs.non_combat_generation, rng);
    assert_eq!(format!("{:?}", shared.rngs), shared_rngs);
    assert_eq!(roster.player(0).unwrap().rngs, other_rngs);
    assert!(roster.player(0).unwrap().deck.iter().all(|c| !c.upgraded));
}

#[test]
fn immediate_pickups_modify_only_their_owner_for_every_multiplayer_seat() {
    for seats in 2..=4 {
        for owner in 0..seats {
            for id in [RelicId::Whetstone, RelicId::NeowsTalisman, RelicId::PotionBelt] {
                let specs: Vec<_> = (0..seats).map(|i| PlayerSpec {
                    net_id: i as u64 + 1, character: Character::Ironclad
                }).collect();
                let mut roster = MpRoster::new("73001", &specs).unwrap();
                let mut shared = RunManager::new(1, RunOptions::default()).run_ctx().clone();
                shared.total_floor = 7;
                let shared_deck: Vec<_> = shared.deck.iter().map(|c| (c.id, c.upgraded, c.instance_id)).collect();
                let mut personal_rng = roster.player(owner).unwrap().rngs.clone();
                roster.obtain_inventory_relic(&mut shared, owner, id).unwrap();
                assert_eq!(roster.player(owner).unwrap().relics.last().unwrap().floor_added_to_deck, 7);
                assert_eq!(roster.player(owner).unwrap().relics[0].floor_added_to_deck, 1);
                assert_eq!(shared_deck, shared.deck.iter().map(|c| (c.id, c.upgraded, c.instance_id)).collect::<Vec<_>>());
                if id == RelicId::Whetstone {
                    // One UnstableShuffle parent draw on the owner's NonCombatGeneration.
                    personal_rng.non_combat_generation.shuffle(&mut [0u8; 0]);
                }
                assert_eq!(roster.player(owner).unwrap().rngs, personal_rng);
                for (seat, p) in roster.players().iter().enumerate() {
                    let owns = seat == owner;
                    assert_eq!(p.relics.len(), if owns { 2 } else { 1 });
                    assert_eq!(p.max_potion_slots, if owns && id == RelicId::PotionBelt { 5 } else { 3 });
                    assert_eq!(p.deck.iter().filter(|c| c.upgraded).count(),
                        if owns && id != RelicId::PotionBelt { 2 } else { 0 });
                }
                if id == RelicId::NeowsTalisman {
                    let deck = &roster.player(owner).unwrap().deck;
                    assert!(deck[4].upgraded && deck[8].upgraded);
                    assert_eq!(deck[4].id, CardId::StrikeIronclad);
                    assert_eq!(deck[8].id, CardId::DefendIronclad);
                }
            }
        }
    }
}
