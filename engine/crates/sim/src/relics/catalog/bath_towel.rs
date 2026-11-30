use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match hook {
        Hook::AfterPlayerTurnStartLate => {
            if let Ev::Creature(player) = ev { after_player_turn_start_late(combat, r, player); }
        },
        _ => {},
    },
    ..DEFAULT
};

fn after_player_turn_start_late(c: &mut Combat, index: usize, player: CId) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if player == owner && c.players[owner].turn_number <= 1 {
        c.heal(owner, 8);
    }
}
