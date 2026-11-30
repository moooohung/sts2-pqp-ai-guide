use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        // RainbowRing.BeforeSideTurnStart: participating Owner only.
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].counter = 0;
            combat.run.relics[r].counter2 = 0;
            combat.run.relics[r].counter3 = 0;
            combat.run.relics[r].flag1 = false;
        },
        Hook::AfterCardPlayed => combat.relic_rainbow_ring(r, owner, ev),
        Hook::AfterCombatEnd => {
            combat.run.relics[r].counter = 0;
            combat.run.relics[r].counter2 = 0;
            combat.run.relics[r].counter3 = 0;
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_rainbow_ring(&mut self, r: usize, owner: CId, ev: Ev) {
        // RainbowRing.cs AfterCardPlayed: owner, in progress, once per turn.
        let Ev::Card(k) = ev else { return; };
        if self.cards[k as usize].owner != owner || self.is_over || self.run.relics[r].flag1 {
            return;
        }
        match self.cards[k as usize].card_type {
            CardType::Attack => self.run.relics[r].counter += 1,
            CardType::Skill => self.run.relics[r].counter2 += 1,
            CardType::Power => self.run.relics[r].counter3 += 1,
            _ => {}
        }
        if !self.run.relics[r].flag1
            && self.run.relics[r].counter > 0
            && self.run.relics[r].counter2 > 0
            && self.run.relics[r].counter3 > 0
        {
            self.run.relics[r].flag1 = true;
            self.apply_relic_power(owner, PowerId::Strength, 1, Some(owner));
            self.apply_relic_power(owner, PowerId::Dexterity, 1, Some(owner));
        }
    }
}
