use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // LetterOpener.BeforeCombatStart resets SkillsPlayedThisTurn in C#.
    mask: Mask::add(&[Hook::BeforeCombatStart]),
    event: |combat, r, owner, hook, ev| match hook {
        // LetterOpener.BeforeCombatStart initializes SkillsPlayedThisTurn;
        // AfterSideTurnStart leaves turn 1 intact (pre-turn autoplay may count).
        Hook::BeforeCombatStart => combat.run.relics[r].counter = 0,
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number != 1 => {
            combat.run.relics[r].counter = 0;
        },
        Hook::AfterCardPlayed => {
            // LetterOpener.AfterCardPlayed: Owner's third Skill, in progress,
            // deals 5 Unpowered damage with Owner.Creature as dealer.
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Skill
            {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter % 3 == 0 {
                    combat.relic_damage_all_enemies_for_player(owner, 5);
                }
            }
        },
        // LetterOpener.cs AfterCombatEnd resets only IsActivating/status.
        // SkillsPlayedThisTurn survives until the next BeforeCombatStart.
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
