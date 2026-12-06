//! Base values for moves that execute their declared Attack or MultiAttack intent.
//! The move body still decides when to attack, including any live adjustments.

use super::DEADLY_ASC;
use crate::card::CId;
use crate::combat::Combat;
use crate::tables::{IntentType, MonsterKind, StateKind, monster_def};

#[cfg(test)]
pub(super) mod reference;

pub(super) fn stats(kind: MonsterKind, state: &str, asc: i32) -> Option<(i32, i32)> {
    // The event knight inherits the Flail Knight's damage, but retains its own display intent.
    let source = match (kind, state) {
        (MonsterKind::MysteriousKnight, "FLAIL_MOVE" | "RAM_MOVE") => MonsterKind::FlailKnight,
        _ => kind,
    };
    let def = monster_def(source, usize::from(asc >= DEADLY_ASC));
    let state = def.states.iter().find(|s| s.id == state)?;
    let StateKind::Move { intents, .. } = state.kind else { return None };
    intents.iter().find_map(|i| match i.kind {
        IntentType::Attack | IntentType::MultiAttack => Some((i.damage, i.hits)),
        _ => None,
    })
}

pub(super) fn attack(c: &mut Combat, enemy: CId, kind: MonsterKind, state: &str) {
    let (mut damage, hits) = stats(kind, state, c.run.ascension)
        .expect("ported monster attack must have an attack intent");
    if c.run.game_mode == crate::dread::GameMode::Dread {
        damage += crate::dread::attack_damage_bonus(kind, state);
    }
    c.monster_attack_players(enemy, damage, hits);
}
