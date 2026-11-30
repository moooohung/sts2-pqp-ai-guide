use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforePlayPhaseStart if matches!(ev, Ev::Creature(player) if player == owner) && combat.is_player_taking_turn(owner) && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/WhisperingEarring.cs:38 late auto-pre-play callback:
            // existing per-seat BeforePlayPhaseStart follows that seat's setup.
            // Frozen r7 relics/shop_event.py:3725 checks round_number > 1;
            // C# Owner.TurnNumber excludes a round-one extra turn.
            combat.relic_whispering_earring_autoplay(owner);
        },
        _ => {},
    },
    // Models/Relics/PhilosophersStone.cs:32 ModifyMaxEnergy: owner guard above.
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_whispering_earring_resolve_choices(&mut self, owner: CId) {
        // relic fire: relics/shop_event.py:3710-3727
        while !self.is_over {
            let Some(choice) = self.pending_choice.clone() else { break };
            if choice.player != owner {
                self.unported("Whispering Earring choice belongs to another owner");
                return;
            }
            if choice.is_multi() {
                let take = usize::from(choice.max).min(self.choice_options.len());
                for i in 0..take {
                    if self.pending_choice.is_none() || !self.resolve_pending_choice(Some(i)) {
                        return;
                    }
                }
                if self.pending_choice.is_some() && !self.resolve_pending_choice(None) {
                    return;
                }
            } else {
                let selection = (!self.choice_options.is_empty()).then_some(0);
                if !self.resolve_pending_choice(selection) {
                    return;
                }
            }
        }
    }

    pub(in crate::relics) fn relic_whispering_earring_autoplay(&mut self, owner: CId) {
        let previous_play_phase = self.in_play_phase;
        self.in_play_phase = true;
        self.relic_whispering_earring_autoplay_inner(owner);
        self.in_play_phase = previous_play_phase;
    }

    pub(in crate::relics) fn relic_whispering_earring_autoplay_inner(&mut self, owner: CId) {
        // Models/Relics/WhisperingEarring.cs:38: first owner turn, cap 13,
        // first playable hand card. VakuuCardSelector.cs:12 takes first options.
        let turn = self.players[owner].turn_number;
        for _ in 0..13 {
            if self.is_over_or_ending() || self.pending_choice.is_some()
                || self.players[owner].turn_number != turn {
                return;
            }
            let hand: ArrayVec<KRef, MAX_HAND_SIZE> = self.players[owner].hand.iter().copied().collect();
            let Some(k) = hand.into_iter().find(|&k| self.can_play_card(k)) else {
                return;
            };
            // relic fire: relics/shop_event.py:3696 target_type_for
            let target_type = self.card_target_type(k);
            let target = match target_type {
                TargetType::AnyEnemy => self.hittable_enemies().first().copied(),
                TargetType::AnyAlly => self.random_ally_target(self.cards[k as usize].owner),
                TargetType::Self_ => Some(owner),
                _ => None,
            };
            if matches!(target_type, TargetType::AnyEnemy | TargetType::AnyAlly) && target.is_none() {
                return;
            }
            self.remove_card_from_piles(k);
            self.execute_card_play_mode(k, target, true, false, true);
            self.relic_whispering_earring_resolve_choices(owner);
            self.check_combat_end();
            if self.is_over {
                return;
            }
        }
    }
}
