//! Event cards from the original 0.113.0 CardModel implementations.
use crate::{card::{CId, KRef}, combat::{Combat, PileKind, PilePos}, tables::*};

/// CardModel increments CurrentUpgradeLevel before calling OnUpgrade.
pub(crate) fn dingy_upgrade_delta(current_upgrade_level: i32) -> i32 {
    3 + current_upgrade_level
}

pub(crate) fn play(c: &mut Combat, k: KRef, target: Option<CId>) -> bool {
    let owner = c.cards[k as usize].owner;
    match c.cards[k as usize].id {
        CardId::DingyDagger => {
            let Some(target) = target else { c.unported("Dingy Dagger target missing"); return true; };
            c.deal_card_damage(k, target);
        }
        CardId::MightyWeapon => {
            c.deal_card_damage_all(k);
            c.after_card_attack(k, target, |c, k, _, _| add_dazed(c, k, 2));
        }
        CardId::MightyShield => {
            c.gain_card_block(k);
            add_dazed(c, k, 3);
        }
        CardId::GodByrdCard => {
            let damage = c.cards[k as usize].damage
                .unwrap_or(if c.cards[k as usize].upgraded { 40 } else { 30 });
            c.apply_power_from(owner, PowerId::GodByrd, damage, Some(owner), Some(k));
        }
        _ => return false,
    }
    true
}

fn add_dazed(c: &mut Combat, k: KRef, count: usize) {
    let owner = c.cards[k as usize].owner;
    for _ in 0..count {
        if let Some(card) = c.new_card(owner, CardId::Dazed, false) {
            c.add_generated_card(card, PileKind::Draw, PilePos::Random, true);
        }
    }
}
