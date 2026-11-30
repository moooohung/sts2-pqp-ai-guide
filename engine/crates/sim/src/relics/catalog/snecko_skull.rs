use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    power_given_add: Some(|c, r, giver, id, fault| {
        // Models/Relics/SneckoSkull.cs:19: giver == Owner.Creature; no source-card
        // requirement (Poison potions and relics qualify too).
        if giver == Some(c.run.relics[r].owner) && id == PowerId::Poison
            && c.query_relic_enabled(r, fault) { 1 } else { 0 }
    }),
    ..DEFAULT
};
