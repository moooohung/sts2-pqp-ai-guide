use super::*;
use crate::fool::runtime::apply;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    shuffle: Some(after_shuffle),
    event: |combat, _, _, _, _| combat.unported("Fool relic hook"),
    ..DEFAULT
};

fn after_shuffle(c: &mut Combat, index: usize, shuffler: CId) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if shuffler == owner {
        apply(c, owner, PowerId::Aim, 5, owner, None);
    }
}
