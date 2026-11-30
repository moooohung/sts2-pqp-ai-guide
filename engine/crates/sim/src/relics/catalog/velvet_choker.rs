use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // LetterOpener.BeforeCombatStart resets SkillsPlayedThisTurn in C#.
    mask: Mask::add(&[Hook::BeforeCombatStart]),
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            // Models/Relics/VelvetChoker.cs:92: participating Owner.
            combat.run.relics[r].counter = 0;
        },
        Hook::BeforeCombatStart => {
            // Models/Relics/VelvetChoker.cs:74: reset on entering combat.
            combat.run.relics[r].counter = 0;
        },
        // VelvetChoker.cs:63 reads CardPlayStarted history; the counter mirrors it.
        Hook::AfterCardPlayed => {
            combat.run.relics[r].counter = combat.velvet_choker_plays(owner);
        },
        Hook::AfterCombatEnd => combat.run.relics[r].counter = 0,
        _ => {},
    },
    // Models/Relics/SpikedGauntlets.cs:18: owner-only energy.
    max_energy: |_, _, _, energy| energy + 1,
    should_play: |combat, owner, k| if combat.cards[k as usize].owner == owner && combat.velvet_choker_plays(owner) >= 6 { Some(false) } else { None },
    ..DEFAULT
};

impl Combat {
    /// VelvetChoker.GetCardsPlayedThisTurn: Owner's CardPlayStarted entries this turn.
    pub(in crate::relics) fn velvet_choker_plays(&self, owner: CId) -> i32 {
        if !self.combat_started || self.is_over { return 0; }
        self.hist.play_start_cards.iter().filter(|&&k| self.cards[k as usize].owner == owner).count() as i32
    }
}
