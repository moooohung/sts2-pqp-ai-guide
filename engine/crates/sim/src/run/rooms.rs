//! Frozen-r7 `map/room_generation.py`.

use crate::rng::Rng;
use crate::identity::EncounterId;

use super::catalog::{ActDef, EncounterDef};
use crate::{card::Card, tables::{CardId, VarKey}};

/// Dowsing.RoomsEntered (0.113.0 `Models/Cards/Dowsing.cs`); absent var means 0.
fn dowsing_rooms_entered(card: &Card) -> i32 { card.var(VarKey::RoomsEntered).unwrap_or(0) }

/// Dowsing.ModifyUnknownMapPointRoomTypes: any Dowsing with RoomsEntered >= 3
/// removes Monster and Elite from the Unknown point's possible room types.
pub(crate) fn dowsing_blocks_combat(deck: &[Card]) -> bool {
    deck.iter().any(|c| c.id == CardId::Dowsing && dowsing_rooms_entered(c) >= 3)
}

/// Dowsing.BeforeRoomEntered for the first room of an Unknown map point
/// (CurrentRoomCount <= 1; the caller supplies only that case): each deck
/// Dowsing counts the room; returns the deck indices that reached four and
/// must be CompleteQuest'ed and TransformTo<Abundance> in deck order.
pub(crate) fn dowsing_enter_unknown(deck: &mut [Card]) -> Vec<usize> {
    let mut completed = Vec::new();
    for (index, card) in deck.iter_mut().enumerate().filter(|(_, c)| c.id == CardId::Dowsing) {
        let entered = dowsing_rooms_entered(card) + 1;
        for (key, value) in [(VarKey::RoomsEntered, entered), (VarKey::Rooms, (4 - entered).max(1))] {
            if let Some((_, v)) = card.vars.iter_mut().find(|(k, _)| *k == key) { *v = value; }
        }
        if entered >= 4 { completed.push(index); }
    }
    completed
}

#[derive(Clone, Debug)]
pub(crate) struct GeneratedRooms {
    pub events: Vec<crate::identity::EventId>,
    pub normal: Vec<EncounterId>,
    pub elite: Vec<EncounterId>,
    pub boss: EncounterId,
    pub public_boss: crate::identity::PublicBossId,
    pub ancient: Option<crate::identity::EventId>,
    pub second_boss: Option<EncounterId>,
}

fn encounter_sequence(
    rng: &mut Rng,
    pool: &'static [EncounterDef],
    count: usize,
    out: &mut Vec<EncounterId>,
    previous_pool: &'static [EncounterDef],
) {
    let mut bag: Vec<EncounterDef> = Vec::with_capacity(pool.len());
    for _ in 0..count {
        if bag.is_empty() {
            bag.extend_from_slice(pool);
        }
        // C# ActModel.AddWithoutRepeatingTags compares against the last encounter
        // in the shared output list, including across the weak/regular pool switch.
        let last = out.last().and_then(|id| {
            pool.iter()
                .chain(previous_pool.iter())
                .find(|row| row.id == *id)
                .copied()
        });
        let eligible = |row: &EncounterDef| {
            last.is_none_or(|prev| row.id != prev.id && row.tags & prev.tags == 0)
        };
        let reject = bag.iter().any(eligible);
        loop {
            // r7 samples the whole bag before rejecting a same/tag-overlap row.
            let roll = rng.next_double(0.0, 1.0) * bag.len() as f64;
            let index = roll.floor() as usize;
            if index >= bag.len() {
                break;
            }
            if reject && !eligible(&bag[index]) {
                continue;
            }
            out.push(bag.remove(index).id);
            break;
        }
    }
}

pub(crate) fn generate_rooms(
    act: &'static ActDef,
    rng: &mut Rng,
    shared_ancients: &[crate::identity::EventId],
    double_boss: bool,
) -> GeneratedRooms {
    generate_rooms_for_party(act, rng, shared_ancients, double_boss, false)
}

pub(crate) fn generate_rooms_for_party(
    act: &'static ActDef, rng: &mut Rng, shared_ancients: &[crate::identity::EventId],
    double_boss: bool, multiplayer: bool,
) -> GeneratedRooms {
    let mut events = act.events.to_vec();
    rng.shuffle(&mut events);

    let mut normal = Vec::with_capacity(act.num_rooms);
    encounter_sequence(rng, act.weak, act.weak_count, &mut normal, act.weak);
    encounter_sequence(
        rng,
        act.normal,
        act.num_rooms - usize::from(multiplayer) - act.weak_count,
        &mut normal,
        act.weak,
    );

    let mut elite = Vec::with_capacity(15);
    encounter_sequence(rng, act.elite, 15, &mut elite, act.elite);

    let boss = act.bosses[rng.choice_index(act.bosses.len())];
    let ancient_count = act.ancients.len() + shared_ancients.len();
    let ancient = if ancient_count == 0 {
        None
    } else {
        let i = rng.choice_index(ancient_count);
        if i < act.ancients.len() {
            Some(act.ancients[i])
        } else {
            Some(shared_ancients[i - act.ancients.len()])
        }
    };

    let second_boss = if double_boss {
        let remaining: Vec<EncounterId> = act
            .bosses
            .iter()
            .copied()
            .filter(|id| *id != boss)
            .collect();
        Some(remaining[rng.choice_index(remaining.len())])
    } else {
        None
    };

    GeneratedRooms {
        events,
        normal,
        elite,
        boss,
        public_boss: crate::identity::PublicBossId::from_name(boss.name()).expect("source-backed public boss identity"),
        ancient,
        second_boss,
    }
}

impl GeneratedRooms {
    /// Search determinization: a fresh sample, from `rng` only, of the rooms not entered
    /// yet. `entered` is how many (events, normal, elite) the act already used; None for an
    /// act not started, whose boss and second boss are hidden too and are re-drawn. Kept:
    /// the started act's boss (on its map) and every ancient (see `crate::determinize`).
    pub(crate) fn resample_unentered(&mut self, act: &'static ActDef, rng: &mut Rng, multiplayer: bool,
        entered: Option<(usize, usize, usize)>) {
        fn splice<T: Copy>(seq: &mut Vec<T>, from: usize, fresh: &[T]) {
            let len = seq.len();
            seq.truncate(from);
            seq.extend(fresh.iter().copied().skip(seq.len()).take(len.saturating_sub(seq.len())));
        }
        let fresh = generate_rooms_for_party(act, rng, &[], self.second_boss.is_some(), multiplayer);
        let (events, normal, elite) = entered.unwrap_or_default();
        splice(&mut self.events, events, &fresh.events);
        splice(&mut self.normal, normal, &fresh.normal);
        splice(&mut self.elite, elite, &fresh.elite);
        if entered.is_none() {
            (self.boss, self.public_boss, self.second_boss) = (fresh.boss, fresh.public_boss, fresh.second_boss);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dowsing_counts_unknown_rooms_blocks_combat_at_three_and_completes_at_four() {
        // Dowsing.cs (0.113.0): Rooms = max(1, 4 - RoomsEntered); quest at 4.
        let mut deck = vec![Card::from_factory(CardId::Dowsing, false, 1).unwrap()];
        for entered in 1..=3 {
            assert!(!dowsing_blocks_combat(&deck));
            assert!(dowsing_enter_unknown(&mut deck).is_empty());
            assert_eq!(deck[0].var(VarKey::RoomsEntered), Some(entered));
            assert_eq!(deck[0].var(VarKey::Rooms), Some((4 - entered).max(1)));
        }
        assert!(dowsing_blocks_combat(&deck));
        assert_eq!(dowsing_enter_unknown(&mut deck), vec![0]);
    }

    #[test]
    fn regular_encounters_reject_tags_from_the_last_weak_encounter() {
        static WEAK: &[EncounterDef] = &[EncounterDef { id: EncounterId::FuzzyWurmCrawlerWeak, tags: 1 }];
        static NORMAL: &[EncounterDef] = &[
            EncounterDef { id: EncounterId::NibbitsNormal, tags: 1 },
            EncounterDef { id: EncounterId::MawlerNormal, tags: 2 },
        ];
        for seed in 0..32 {
            let mut rng = Rng::new(seed);
            let mut out = vec![EncounterId::FuzzyWurmCrawlerWeak];
            encounter_sequence(&mut rng, NORMAL, 1, &mut out, WEAK);
            assert_eq!(out, [EncounterId::FuzzyWurmCrawlerWeak, EncounterId::MawlerNormal], "seed {seed}");
        }
    }

    #[test]
    fn overlapping_tags_are_allowed_when_the_entire_bag_overlaps() {
        static WEAK: &[EncounterDef] = &[EncounterDef { id: EncounterId::FuzzyWurmCrawlerWeak, tags: 1 }];
        static NORMAL: &[EncounterDef] = &[EncounterDef { id: EncounterId::NibbitsNormal, tags: 1 }];
        let mut rng = Rng::new(17);
        let mut out = vec![EncounterId::FuzzyWurmCrawlerWeak];
        encounter_sequence(&mut rng, NORMAL, 1, &mut out, WEAK);
        assert_eq!(out, [EncounterId::FuzzyWurmCrawlerWeak, EncounterId::NibbitsNormal]);
    }
}
