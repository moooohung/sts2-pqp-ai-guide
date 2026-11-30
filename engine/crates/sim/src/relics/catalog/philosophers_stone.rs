use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCreatureAddedToCombat => {
            // Models/Relics/PhilosophersStone.cs:41 AfterCreatureAddedToCombat: opposing side only.
            if let Ev::Creature(c) = ev && combat.cr(c).side != combat.cr(owner).side {
                combat.apply_relic_power(c, PowerId::Strength, 1, None);
            }
        },
        _ => {},
    },
    // Models/Relics/PhilosophersStone.cs:32 ModifyMaxEnergy: owner guard above.
    max_energy: |_, _, _, energy| energy + 1,
    // CombatRoom.cs:203 applies this before monster starting powers; summons use the normal event.
    initial_enemy: Some(|c, r, enemy| c.relic_event(r, Hook::AfterCreatureAddedToCombat, Ev::Creature(enemy))),
    ..DEFAULT
};
