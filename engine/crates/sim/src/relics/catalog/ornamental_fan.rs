use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter % 3 == 0 {
                    combat.relic_gain_block_for_owner(owner, 4);
                }
            }
        },
        // OrnamentalFan.AfterCombatEnd clears only IsActivating; the
        // attack count survives until Owner's next BeforeSideTurnStart.
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
