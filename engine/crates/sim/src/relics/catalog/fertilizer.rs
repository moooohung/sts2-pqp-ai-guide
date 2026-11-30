use super::*;
use crate::fool::runtime::apply;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match (hook, ev) {
        (Hook::AfterCardGeneratedForCombat, Ev::Generated { card, creator, .. }) => after_card_generated(combat, r, card, creator),
        _ => combat.unported("Fool relic hook"),
    },
    ..DEFAULT
};

fn after_card_generated(c: &mut Combat, index: usize, card: KRef, creator: Option<CId>) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if creator == Some(owner)
        && c.cards[card as usize].id == CardId::Sadness {
        apply(c, owner, PowerId::Strength, 1, owner, None);
    }
}
