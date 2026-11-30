use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    hit_count: |c, index, source, count| {
        let relic = &c.run.relics[index];
        if count <= 1 { return count; }
        if source.is_some_and(|k| {
            let card = &c.cards[k as usize];
            card.owner == relic.owner && card.card_type == CardType::Attack
        }) { count + 1 } else { count }
    },
    ..DEFAULT
};
