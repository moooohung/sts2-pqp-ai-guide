use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterCardExhausted => {
            // The attribution-sensitive body runs in fire_relic_after_card_exhausted.
        },
        Hook::AfterTurnEnd if ev.is_player_side() => {
            // JossPaper.AfterSideTurnEnd buffers ethereal exhausts until
            // Owner participates, then DrawIfThresholdMet uses that Owner.
            let buffered = combat.run.relics[r].counter2;
            if buffered > 0 {
                combat.run.relics[r].counter += buffered;
                combat.run.relics[r].counter2 = 0;
                let draws = combat.run.relics[r].counter / 5;
                // JossPaper.cs:128: snapshot, keep the remainder, then draw.
                combat.run.relics[r].counter %= 5;
                if draws > 0 {
                    combat.draw_cards(owner, draws, false);
                }
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].counter2 = 0,
        _ => {},
    },
    attributed_exhaust: Some(Combat::relic_joss_after_exhaust),
    ..DEFAULT
};

impl Combat {
    pub(crate) fn relic_joss_after_exhaust(&mut self, r: usize, k: KRef, exhausted_by_ethereal: bool) -> bool {
        // JossPaper.cs AfterCardExhausted / DrawIfThresholdMet.
        let owner = self.run.relics[r].owner;
        if self.cards[k as usize].owner != owner {
            return false;
        }
        if !self.relic_enabled(r) { return false; }
        if exhausted_by_ethereal {
            self.run.relics[r].counter2 += 1;
            return false;
        }
        self.run.relics[r].counter += 1;
        let draws = self.run.relics[r].counter / 5;
        if draws <= 0 { return false; }
        // JossPaper.cs:128: snapshot the count and keep the remainder before Draw.
        self.run.relics[r].counter %= 5;
        self.draw_cards_for_branch(owner, draws);
        true
    }
}
