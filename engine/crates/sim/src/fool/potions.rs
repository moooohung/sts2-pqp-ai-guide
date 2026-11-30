//! FoolPotionPool effects; generated card owner and creator are intentionally distinct.
use crate::{
    card::{CId, CostExpiry},
    combat::{Combat, PileKind, PilePos, MAX_HAND_SIZE},
    tables::{CardId, CardTag, PotionId, PowerId},
};
use super::runtime::{apply, generate};

/// UnlockState.CharacterCardPools follows ModelDb order, not engine enum ordinals.
pub fn source_characters(c: &mut Combat) -> Vec<crate::character::Character> {
    use crate::character::Character::*;
    if c.run.all_cards_unlocked != Some(true) {
        c.unported("Fool generation requires explicit character unlock profile");
        return Vec::new();
    }
    vec![Ironclad, Silent, Regent, Necrobinder, Defect, Fool]
}

/// `character.CardPool.GetUnlockedCards(UnlockState, CardMultiplayerConstraint)` after
/// `CardFactory.FilterForCombat`, in pool order. That is exactly the audited in-combat
/// transform list of the character's basic Strike (see cardgen.rs), which, unlike
/// `CARD_POOLS`, also exists for every character's multiplayer variant.
pub fn character_combat_pool(c: &mut Combat, character: crate::character::Character) -> Option<Vec<CardId>> {
    if c.run.all_cards_unlocked != Some(true) {
        c.unported("Fool generation requires explicit character unlock profile"); return None;
    }
    let Some(ids) = crate::cardgen::character_combat_pool(character, c.players.len() > 1) else {
        c.unported("Fool character combat pool missing"); return None;
    };
    Some(ids)
}

pub fn melody_pool(c: &mut Combat, owner: CId, only: Option<CardTag>) -> Vec<CardId> {
    let mut pool = Vec::new();
    for character in source_characters(c) {
        let Some(cards) = character_combat_pool(c, character) else { return Vec::new(); };
        for id in cards {
            let Some(info) = crate::tables::card_info(id, false) else {
                c.unported("Fool unlocked card factory missing"); return Vec::new();
            };
            if info.gen_combat && info.tags.iter().any(|&t| match only {
                Some(tag) => t == tag,
                None => matches!(t, CardTag::Wah | CardTag::Cho | CardTag::Ki),
            }) { pool.push(id); }
        }
    }
    let _ = owner;
    pool
}

pub fn play(c: &mut Combat, owner: CId, potion: PotionId, target: Option<CId>) -> bool {
    if !matches!(potion, PotionId::Precisionpotion | PotionId::Bottledsong | PotionId::Crystallineeuphoria) {
        return false;
    }
    let Some(target) = target else {
        c.unported("Fool targeted potion missing target"); return true;
    };
    match potion {
        PotionId::Precisionpotion => { apply(c, target, PowerId::Aim, 21, owner, None); }
        PotionId::Bottledsong => {
            let mut cards = Vec::new();
            for tag in [CardTag::Wah, CardTag::Cho, CardTag::Ki] {
                let pool = melody_pool(c, target, Some(tag));
                for card in c.generate_pool_cards(target, &pool, 1, true) {
                    c.cards[card as usize].set_energy_cost(0, CostExpiry::Turn, false);
                    cards.push(card);
                }
            }
            c.add_generated_card_batch_by(&cards, PileKind::Hand, PilePos::Bottom, Some(owner));
        }
        PotionId::Crystallineeuphoria => {
            generate(c, target, owner, CardId::Joy, 3, false, PileKind::Hand);
            let count = MAX_HAND_SIZE.saturating_sub(c.players[target].hand.len()) as i32;
            generate(c, target, owner, CardId::Sadness, count, false, PileKind::Hand);
        }
        _ => unreachable!(),
    }
    true
}
