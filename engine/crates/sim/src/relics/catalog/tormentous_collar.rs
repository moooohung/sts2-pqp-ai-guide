use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, ev| match hook {
        Hook::BeforeSideTurnStart => {
            if ev.is_player_side() { before_side_turn_start(combat, r, &combat.fool_participants(Side::Player)); }
        },
        _ => {},
    },
    ..DEFAULT
};

fn before_side_turn_start(c: &mut Combat, index: usize, participants: &[CId]) {
    let relic = &c.run.relics[index];
    let owner = relic.owner;
    if c.run.room_type == RoomType::Elite
        && participants.contains(&owner) && c.players[owner].turn_number <= 1 {
        for enemy in c.hittable_enemies() { c.apply_power_to(enemy, PowerId::Weak, 2, Some(owner)); }
    }
}
