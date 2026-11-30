use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => combat.run.relics[r].counter = 0,
        // Kusarigama.cs:133 also resets after combat.
        Hook::AfterCombatEnd => combat.run.relics[r].counter = 0,
        Hook::AfterCardPlayed => {
            // Kusarigama.AfterCardPlayed: Owner's third Attack in progress;
            // CombatTargets selects the victim, damage is Unpowered.
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter % 3 == 0
                    && let Some(target) = combat.relic_random_enemy()
                {
                    combat.plain_damage(Some(owner), target, 6, Props::UNPOWERED, None);
                }
            }
        },
        // Kusarigama.AfterSideTurnEnd resets only participating Owner.
        Hook::AfterTurnEnd if ev.is_player_side() => {
            combat.run.relics[r].counter = 0;
        },
        _ => {},
    },
    ..DEFAULT
};
