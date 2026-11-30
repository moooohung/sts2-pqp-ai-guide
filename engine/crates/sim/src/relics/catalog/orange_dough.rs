use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/OrangeDough.cs:21: distinct unlocked colorless
            // combat cards, multiplayer filtering, CombatCardGeneration RNG.
            let cards = combat.generate_unlocked_colorless_cards(owner, 2);
            for k in cards {
                combat.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
