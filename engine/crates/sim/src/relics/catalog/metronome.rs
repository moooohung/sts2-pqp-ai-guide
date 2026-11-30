use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Metronome.AfterRoomEntered(CombatRoom) resets before any orb channels.
    // AfterOrbChanneled uses the owner-bearing channel_orb dispatch.
    mask: Mask::add(&[Hook::BeforeCombatStart]),
    event: |combat, r, _, hook, _| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            combat.run.relics[r].counter = 0;
        },
        _ => {},
    },
    // Activate exactly once at seven; the all-enemy damage consumes no RNG.
    orb_channeled: Some(|c, r, player| {
        c.run.relics[r].counter += 1;
        if c.run.relics[r].counter == 7 { c.relic_damage_all_enemies_for_player(player, 30); }
    }),
    ..DEFAULT
};
