use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].counter2 = combat.run.relics[r].counter;
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterCardPlayed => {
            // Pocketwatch.AfterCardPlayed ignores terminal and other-owner plays.
            if let Ev::Card(k) = ev && !combat.is_over && combat.cards[k as usize].owner == owner {
                combat.run.relics[r].counter += 1;
            }
        },
        Hook::AfterCombatEnd => {
            combat.run.relics[r].counter = 0;
            combat.run.relics[r].counter2 = 0;
        },
        _ => {},
    },
    // Pocketwatch.ModifyHandDraw excludes only Owner's first turn.
    hand_draw: |combat, r, owner, draw, late| if !late && combat.players[owner].turn_number != 1 && combat.run.relics[r].counter2 <= 3 { draw + 3 } else { draw },
    ..DEFAULT
};
