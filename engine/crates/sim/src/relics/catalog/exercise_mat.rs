use super::*;
use crate::fool::runtime::apply;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        (Hook::AfterSideTurnStart, Ev::Side(side)) => {
            let participants = combat.fool_participants(side);
            after_side_turn_start(combat, r, &participants);
        },
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};

fn after_side_turn_start(c: &mut Combat, index: usize, participants: &[CId]) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if participants.contains(&owner)
        && c.players[owner].turn_number <= 1 {
        apply(c, owner, PowerId::Stretch, 6, owner, None);
    }
}
