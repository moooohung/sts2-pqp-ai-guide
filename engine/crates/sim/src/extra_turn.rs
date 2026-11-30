//! C# CombatManager.SwitchFromPlayerToEnemySide / SwitchSides extra-player list.

use crate::card::CId;
use crate::combat::Combat;
use crate::tables::PowerId;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ExtraTurnSource {
    Power(crate::creature::PRef),
    Relic(usize),
}

impl Combat {
    pub fn is_player_taking_turn(&self, owner: CId) -> bool {
        self.players.is_player(owner)
            && (self.extra_turn_players == 0 || self.extra_turn_players & (1 << owner) != 0)
    }

    /// Hook.ShouldTakeExtraTurn: early listeners win before ordinary listeners.
    pub(crate) fn should_take_extra_turn_now(&mut self) -> bool {
        let mut mask = 0;
        self.extra_turn_sources.fill(None);
        for owner in 0..self.players.len() as CId {
            let source = (0..self.run.relics.len())
                .find(|&r| self.relic_should_take_extra_turn(r, owner) == Some(true))
                .map(ExtraTurnSource::Relic)
                .or_else(|| self.find_power(owner, PowerId::Ambergris)
                    .filter(|&p| self.powers[p as usize].amount > 0 && self.players[owner].hooks_active)
                    .map(ExtraTurnSource::Power));
            self.extra_turn_sources[owner as usize] = source;
            if source.is_some() { mask |= 1 << owner; }
        }
        self.extra_turn_players = mask;
        mask != 0
    }

    pub(crate) fn fire_after_taking_extra_turn_now(&mut self) {
        for owner in 0..self.players.len() as CId {
            match self.extra_turn_sources[owner as usize].take() {
                Some(ExtraTurnSource::Power(p)) => {
                    self.modify_power_instance(p, -1, None, None);
                }
                Some(ExtraTurnSource::Relic(r)) => self.relic_after_taking_extra_turn(r, owner),
                None => {}
            }
        }
    }
}
