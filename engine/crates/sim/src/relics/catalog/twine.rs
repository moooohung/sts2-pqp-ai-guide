use super::*;
use crate::fool::runtime::ArrowEvent;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, _, _, _| combat.unported("Fool relic hook"),
    arrow: |c, index, event| {
        let relic = &c.run.relics[index];
        if let ArrowEvent::Dislodged { owner, .. } = event
            && relic.owner == owner {
            c.power_gain_unpowered_block(owner, 4);
        }
    },
    ..DEFAULT
};
