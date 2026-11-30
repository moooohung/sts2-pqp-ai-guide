use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // TuningFork.cs AfterCardPlayed: persistent SkillsPlayed, including
            // terminal plays; subtract the threshold only after gaining block.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Skill
            {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter >= 10 {
                    combat.relic_gain_block_for_owner(owner, 7);
                    combat.run.relics[r].counter -= 10;
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
