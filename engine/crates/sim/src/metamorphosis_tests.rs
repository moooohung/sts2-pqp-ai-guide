use super::*;
use crate::run::{RunManager, RunOptions};

/// The Fool's owner generation reads the evaluated combat pool instead of an audited
/// STRIKE_FOOL list; for every audited character both sources are identical in solo.
#[test]
fn evaluated_combat_pools_equal_the_audited_strike_transform_lists() {
    for character in crate::character::Character::ALL {
        if character == crate::character::Character::Fool { continue; }
        let strike = format!("STRIKE_{}", character.name());
        let (_, _, names) = CSHARP_TRANSFORMS.iter().find(|(mp, name, _)| !*mp && *name == strike).unwrap();
        let pool: Vec<_> = character_pool(character.into(), false, None, None).unwrap().iter()
            .map(|id| id.name().strip_suffix("_CARD").unwrap_or(id.name())).collect();
        assert_eq!(pool, names.to_vec(), "{character}");
    }
}

#[test]
fn new_mp_metamorphosis_samples_owners_attack_pool_with_replacement() {
    for character in crate::character::Character::ALL {
        for upgraded in [false, true] {
            let run = RunManager::new(7, RunOptions::default()).run_ctx().clone();
            let mut c = Combat::new(run, 1);
            c.run.relics.clear();
            c.add_player(50, 50, 3, 0, &[]);
            c.set_character_pool(1, character).unwrap();
            c.players[1].character = Some(character);
            c.setup_encounter("TUNNELER_WEAK", &mut crate::rng::Rng::new(1));
            c.start_combat();
            c.players[1].hand.clear();
            c.players[1].draw.clear();
            c.players[1].energy = 3;
            // Audited STRIKE_* lists; the Fool has no audited list yet, so its evaluated
            // multiplayer FoolCardPool combat pool.
            let candidates: Vec<CardId> = if character == crate::character::Character::Fool {
                character_pool(crate::character::CardPool::Fool, true, None, None).unwrap().to_vec()
            } else {
                let strike = format!("STRIKE_{}", character.name());
                let (_, _, names) = CSHARP_TRANSFORMS.iter()
                    .find(|(mp, name, _)| *mp && *name == strike).unwrap();
                names.iter().filter_map(|name| CardId::ALL.into_iter()
                    .find(|id| id.name().strip_suffix("_CARD").unwrap_or(id.name()) == *name)).collect()
            };
            let pool: Vec<_> = candidates.into_iter()
                .filter(|id| card_info(*id, false).unwrap().card_type == CardType::Attack)
                .collect();
            let count = if upgraded { 5 } else { 3 };
            let mut rng = c.run.rngs.combat_card_generation.clone();
            let expected: Vec<_> = (0..count).map(|_| pool[rng.choice_index(pool.len())]).collect();
            let other = c.players[0].draw.clone();
            let k = c.new_card(1, CardId::Metamorphosis, upgraded).unwrap();
            let first = c.cards.len();
            c.players[1].hand.push(k);
            assert!(c.play_card(1, 0, None));
            assert!(c.fault.is_none(), "{:?}", c.fault);
            assert_eq!(c.cards[first..].iter().map(|c| c.id).collect::<Vec<_>>(), expected);
            assert!(c.cards[first..].iter().all(|c| c.owner == 1
                && c.cv.combat_star_cost_override == Some(0)));
            assert_eq!(c.players[1].draw.len(), count);
            assert_eq!(c.players[0].draw, other);
            assert_eq!(c.run.rngs.combat_card_generation.counter, rng.counter);
        }
    }
}
