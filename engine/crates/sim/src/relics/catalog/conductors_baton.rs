use super::*;
use crate::fool::{melody::MelodyTags, runtime::apply};

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        (Hook::BeforeSideTurnStart, Ev::Side(side)) => {
            let participants = combat.fool_participants(side);
            before_side_turn_start(combat, r, &participants);
        },
        (Hook::AfterCardPlayed, Ev::Card(k)) => after_card_played(combat, r, k),
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};

fn after_card_played(c: &mut Combat, index: usize, card: KRef) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if c.cards[card as usize].owner == owner
        && !relic.flag1 && !c.is_over
        && c.players[owner].fool.melody.melodies_this_turn() >= MelodyTags::ALL.len() as i32 {
        c.run.relics[index].flag1 = true;
        apply(c, owner, PowerId::ConductorsBaton, 1, owner, None);
    }
}

fn before_side_turn_start(c: &mut Combat, index: usize, participants: &[CId]) {
    let relic = &mut c.run.relics[index];
    if participants.contains(&relic.owner) {
        relic.flag1 = false;
    }
}
