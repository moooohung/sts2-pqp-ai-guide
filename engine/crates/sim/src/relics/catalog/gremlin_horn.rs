use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    enemy_death: Some(|c, owner, _| {
        c.relic_gain_energy_for_owner(owner, 1);
        c.draw_cards(owner, 1, false);
    }),
    ..DEFAULT
};
