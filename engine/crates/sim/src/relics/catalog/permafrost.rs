use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // LetterOpener.BeforeCombatStart resets SkillsPlayedThisTurn in C#.
    mask: Mask::add(&[Hook::BeforeCombatStart]),
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => combat.run.relics[r].flag1 = false,
        Hook::AfterCardPlayed => {
            // Permafrost.AfterCardPlayed: Owner's first Power, in progress;
            // AfterRoomEntered resets activation (our combat-entry reset above).
            if let Ev::Card(k) = ev
                && !combat.is_over
                && !combat.run.relics[r].flag1
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Power
            {
                combat.run.relics[r].flag1 = true;
                combat.relic_gain_block_for_owner(owner, 7);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
