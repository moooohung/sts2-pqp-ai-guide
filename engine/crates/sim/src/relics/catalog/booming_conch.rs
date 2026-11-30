use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // BoomingConch.cs AfterSideTurnStart is missing from the frozen r7 metadata.
    mask: Mask::add(&[Hook::AfterSideTurnStart]),
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 && combat.run.room_type == RoomType::Elite => {
            // BoomingConch.cs AfterSideTurnStart: first Owner turn in Elite.
            combat.relic_gain_energy_for_owner(owner, 1);
        },
        _ => {},
    },
    // BoomingConch.cs ModifyHandDraw uses real room type and Owner turn.
    hand_draw: |combat, _, owner, draw, late| if !late && combat.players[owner].turn_number <= 1 && combat.run.room_type == RoomType::Elite { draw + 2 } else { draw },
    ..DEFAULT
};
