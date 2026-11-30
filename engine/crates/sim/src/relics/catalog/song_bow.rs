use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        // SongBow/Storyteller.AfterRoomEntered(CombatRoom).
        (Hook::BeforeCombatStart, _) => {
            let owner = combat.run.relics[r].owner;
            crate::fool::runtime::apply(combat, owner, PowerId::Aim, 6, owner, None);
        },
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};
