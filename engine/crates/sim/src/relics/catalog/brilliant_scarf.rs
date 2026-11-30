use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterCardPlayed => {
            // Models/Relics/BrilliantScarf.cs AfterCardPlayed: manual Owner plays.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && !combat.pending_play.last().is_some_and(|p| p.card == k && p.is_auto)
            {
                combat.run.relics[r].counter += 1;
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].counter = 0,
        _ => {},
    },
    energy_cost: |combat, r, owner, k, cost, late| if late && combat.run.relics[r].counter == 5 && combat.cards[k as usize].owner == owner && (combat.players[owner].hand.contains(&k) || combat.players[owner].play.contains(&k) || combat.active_card == Some(k)) { 0 } else { cost },
    star_cost: |combat, r, owner, k, cost| if combat.run.relics[r].counter == 5 && combat.cards[k as usize].owner == owner && (combat.players[owner].hand.contains(&k) || combat.players[owner].play.contains(&k) || combat.active_card == Some(k)) { 0 } else { cost },
    ..DEFAULT
};
