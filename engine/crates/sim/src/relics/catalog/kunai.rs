use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterCardPlayed => {
            // Kunai.cs AfterCardPlayed: only Owner's attacks while in progress.
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter % 3 == 0 {
                    combat.apply_relic_power(owner, PowerId::Dexterity, 1, Some(owner));
                }
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].counter = 0,
        _ => {},
    },
    ..DEFAULT
};
