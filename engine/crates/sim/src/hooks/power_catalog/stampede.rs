use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    auto_post_play: true,
    before_turn_end: Some(|combat, p, owner, side| {
        if side != combat.cr(owner).side {
            return;
        }
        combat.stampede_autoplays(p, owner, 0);
    }),
    ..DEFAULT
};

impl Combat {
    /// Models/Powers/StampedePower.cs:19-31 re-queries the current hand and samples
    /// Shuffle once per iteration, awaiting the complete child AutoPlay each time.
    pub(in crate::hooks) fn stampede_autoplays(&mut self, p: PRef, owner: CId, mut next_iteration: i32) {
        // The C# loop condition reads this instance's current Amount on each iteration.
        while next_iteration < self.powers[p as usize].amount {
            // StampedePower.cs:24-31 has no ending guard: it still samples CombatCardSelection.
            // CardCmd.AutoPlay (CardCmd.cs:36-39) then refuses the selected card,
            // leaving it in hand for subsequent iterations.
            let candidates: Vec<_> = self.players[owner].hand.iter().copied()
                .filter(|&k| self.cards[k as usize].card_type == CardType::Attack
                    && !self.cards[k as usize].is_unplayable()).collect();
            if candidates.is_empty() { return; }
            let i = self.run.rngs.combat_card_selection.choice_index(candidates.len());
            next_iteration += 1;
            self.auto_play_card(candidates[i], None, false);
            if self.pending_choice.is_some() {
                if let Some(walk) = self.pending_turn_end_hooks.as_mut() {
                    walk.stampede = Some((p, owner, next_iteration));
                } else {
                    self.unported("Stampede selector outside a resumable turn-end listener walk");
                }
                return;
            }
        }
    }
}
