use super::*;
use crate::fool::runtime::apply;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        // SongBow/Storyteller.AfterRoomEntered(CombatRoom).
        (Hook::BeforeCombatStart, _) => {
            let owner = combat.run.relics[r].owner;
            apply(combat, owner, PowerId::Aim, 12, owner, None);
        },
        (Hook::BeforeTurnEnd, Ev::Side(side)) => {
            let participants = combat.fool_participants(side);
            before_side_turn_end(combat, r, &participants);
        },
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};

fn before_side_turn_end(c: &mut Combat, index: usize, participants: &[CId]) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if participants.contains(&owner) {
        apply(c, owner, PowerId::Aim, 3, owner, None);
    }
}
