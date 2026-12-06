//! Read-only public combat presentation queries used by the frame encoder.

use crate::{card::{Card, CId, KRef}, card_preview::CardPreviewVar, combat::Combat};

#[derive(Clone, Copy, Debug, Default)]
pub struct HandCardObservation {
    pub playable: bool,
    pub reason: i32,
    pub energy_color: i32,
    pub star_color: i32,
    pub energy_cost: i32,
    pub star_cost: i32,
    pub keyword_bits: u16,
}

impl Combat {
    pub fn hand_card_observation(&self, k: KRef) -> Result<HandCardObservation, &'static str> {
        let card = &self.cards[k as usize];
        let owner = card.owner;
        let playable = self.can_play_card_readonly(k)?;
        let energy = self.modified_card_cost_readonly(owner, k)?.max(0);
        let star = self.modified_star_cost_readonly(k)?.max(0);
        let logic = self.card_playability_readonly(k)?;
        let any_ally = self.card_target_type(k) == crate::tables::TargetType::AnyAlly
            && (0..self.players.len() as u8).filter(|&p| self.cr(p).is_alive()).count() <= 1;
        let mut hook_blocked = !self.powers_allow_card_play(k) || !self.cards_allow_hand_card_play(k, false);
        let mut fault = None;
        for r in 0..self.run.relics.len() {
            if self.query_relic_should_play(r, self.run.relics[r].owner, k, &mut fault) == Some(false) {
                hook_blocked = true;
            }
        }
        if let Some(reason) = fault { return Err(reason); }
        let mut reason = 0;
        if self.card_keywords(k) & crate::tables::KW_UNPLAYABLE != 0 { reason |= 1 << 1; }
        if hook_blocked { reason |= 1 << 2; }
        if !logic { reason |= 1 << 3; }
        if energy > self.players[owner].energy { reason |= 1 << 4; }
        if star > self.players[owner].stars { reason |= 1 << 5; }
        if any_ally { reason |= 1 << 6; }
        if !playable && reason == 0 { reason |= 1 << 2; }
        let color = |cost, base, insufficient| {
            if !playable && insufficient { 3 } else if cost > base { 2 } else if cost < base { 1 } else { 0 }
        };
        let local = card.local_energy_cost();
        let energy_color = color(energy, local.max(0), energy > self.players[owner].energy);
        let star_color = color(star, card.star_cost.max(0), star > self.players[owner].stars);
        let keyword_bits = [crate::tables::KW_EXHAUST, crate::tables::KW_ETHEREAL,
            crate::tables::KW_INNATE, crate::tables::KW_UNPLAYABLE, crate::tables::KW_RETAIN,
            crate::tables::KW_SLY, crate::tables::KW_ETERNAL].iter().enumerate()
            .fold(0, |bits, (i, &kw)| if self.card_keywords(k) & kw != 0 { bits | 1 << i } else { bits });
        Ok(HandCardObservation { playable, reason, energy_color, star_color, energy_cost: energy,
            star_cost: star, keyword_bits })
    }

    pub fn cards_drawn_this_turn(&self, owner: u8) -> i32 {
        self.hist.drawn_this_turn[owner as usize]
    }

    pub fn public_power_type(&self, p: crate::creature::PRef) -> crate::tables::PowerType {
        let power = &self.powers[p as usize];
        Self::power_type_for_amount(power.id, power.amount)
    }

    pub fn public_power_stack_type(&self, p: crate::creature::PRef) -> Option<crate::tables::PowerStackType> {
        use crate::tables::{PowerId, PowerStackType};
        let power = &self.powers[p as usize];
        match power.id {
            PowerId::Shrink if power.amount < 0 => Some(PowerStackType::Single),
            PowerId::Monologue if power.vars[0] == 0 => None,
            _ => Some(power.meta().stack_type),
        }
    }

    pub fn public_power_prints_amount(&self, p: crate::creature::PRef) -> bool {
        let power = &self.powers[p as usize];
        self.public_power_stack_type(p) != Some(crate::tables::PowerStackType::Counter)
            || Self::overrides_power_display_amount(power.id)
    }

    fn overrides_power_display_amount(id: crate::tables::PowerId) -> bool {
        use crate::tables::PowerId;
        matches!(id, PowerId::Automation | PowerId::Monologue | PowerId::Sloth | PowerId::Slow |
            PowerId::Tender | PowerId::WitheringPresence | PowerId::Cacophony | PowerId::Feral |
            PowerId::HardenedShell | PowerId::Orbit | PowerId::PaleBlueDot | PowerId::Panache | PowerId::TagTeam)
    }

    pub fn public_power_display_amount(&self, p: crate::creature::PRef) -> i32 {
        use crate::tables::{CardType, PowerId};
        let power = &self.powers[p as usize];
        if self.public_power_stack_type(p) != Some(crate::tables::PowerStackType::Counter) { return 0; }
        match power.id {
            PowerId::Automation | PowerId::Monologue | PowerId::Sloth | PowerId::Slow |
            PowerId::Tender | PowerId::WitheringPresence => power.vars[0],
            PowerId::Cacophony => (33 - power.vars[0]).max(0),
            PowerId::Feral | PowerId::HardenedShell => (power.amount - power.vars[0]).max(0),
            PowerId::Orbit => 4 - power.vars[0].rem_euclid(4),
            PowerId::PaleBlueDot => {
                let attacks = self.hist.play_start_cards.iter().filter(|&&k| {
                    let card = &self.cards[k as usize];
                    card.owner == power.owner && card.card_type == CardType::Attack
                }).count() as i32;
                (5 - attacks).max(0)
            }
            PowerId::Panache => (5 - power.vars[0]).max(0),
            PowerId::TagTeam => 1,
            _ => power.amount,
        }
    }

    pub fn poison_damage_next_turn(&self, p: crate::creature::PRef) -> Result<i32, &'static str> {
        use crate::{combat::Props, tables::PowerId};
        let power = &self.powers[p as usize];
        let owner = power.owner;
        let side = self.cr(owner).side;
        let accelerant = self.all_creatures().into_iter()
            .filter(|&c| self.cr(c).side != side && self.cr(c).is_alive())
            .map(|c| self.power_amount(c, PowerId::Accelerant)).sum::<i32>();
        let count = power.amount.min(1 + accelerant).max(0);
        let mut total = 0;
        for i in 0..count {
            total += self.preview_damage(power.amount - i, None, Some(owner),
                Props::UNBLOCKABLE.or(Props::UNPOWERED), None)?;
        }
        Ok(total)
    }

    pub fn ai_intent_performed(&self, c: u8) -> bool {
        self.cr(c).ai.as_ref().is_some_and(|ai| ai.performing_move)
    }

    /// CREATURES row order used by the frame encoder.
    pub fn creature_observation_row(&self, c: CId) -> Option<usize> {
        if usize::from(c) < self.players.len() { return Some(usize::from(c)); }
        if let Some(row) = self.allies.iter().position(|&a| a == c) { return Some(self.players.len() + row); }
        self.enemies.iter().position(|&e| e == c).map(|row| self.players.len() + self.allies.len() + row)
    }

    /// `CardScope.CloneCard` followed by `UpgradeInternal`, isolated from live combat.
    pub fn upgrade_preview(&self, k: KRef) -> Option<(Card, Vec<CardPreviewVar>)> {
        let mut preview = self.clone();
        preview.upgrade_card(k);
        let vars = preview.card_preview(k, None).ok()?;
        Some((preview.cards[k as usize].clone(), vars))
    }
}
