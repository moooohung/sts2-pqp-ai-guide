//! Entering a solo rest site, taking an option and returning from its rewards.

use super::*;

impl RunManager {
    pub(super) fn rest_actions(&self, out: &mut Vec<RunAction>) {
        for option in &self.rest.options {
            if !rest::is_enabled(option, self.run_ctx()) {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::RestOption);
            a.option_id = Some(option.kind.legacy_id());
            a.rest_option = Some(option.kind);
            a.label = Some(option.label);
            a.description = Some(option.description);
            a.enabled = option.enabled;
            out.push(a);
        }
    }

    pub(super) fn finish_rest_option(&mut self, index: usize) {
        let keep_others = rest::miniature_tent(self.run_ctx());
        rest::disable_after_choice(&mut self.rest, index, keep_others);
        self.run_choice = None;
        if keep_others && self.rest.options.iter().any(|option| rest::is_enabled(option, self.run_ctx())) {
            self.phase = RunPhase::RestSite;
        } else {
            self.phase = RunPhase::MapChoice;
        }
    }

    pub(super) fn prepare_rest_reward(&mut self, index: usize) {
        let keep_others = rest::miniature_tent(self.run_ctx());
        rest::disable_after_choice(&mut self.rest, index, keep_others);
        self.reward_returns_to_rest =
            keep_others && self.rest.options.iter().any(|option| rest::is_enabled(option, self.run_ctx()));
        self.run_choice = None;
    }

    pub(super) fn take_rest_option(&mut self, kind: rest::RestOptionKind) -> Result<(), &'static str> {
        let index = rest::option_index(&self.rest, self.run_ctx(), kind).ok_or("rest option unavailable")?;
        let kind = self.rest.options[index].kind;
        match kind {
            rest::RestOptionKind::Mend => return Err("Mend requires multiplayer run layer"),
            rest::RestOptionKind::Heal => {
                let _ = rest::execute_heal(self.run_ctx_mut());
                if rest::has_heal_followups(self.run_ctx()) {
                    self.prepare_rest_reward(index);
                    self.generate_rest_heal_rewards();
                } else {
                    self.finish_rest_option(index);
                }
            }
            rest::RestOptionKind::Smith => {
                let candidates = rest::upgradable_indices(self.run_ctx_mut());
                if candidates.is_empty() {
                    self.finish_rest_option(index);
                } else {
                    self.run_choice = Some(RunDeckChoice {
                        kind: RunDeckChoiceKind::Smith { rest_option: index },
                        candidates,
                        selected: Vec::new(),
                    });
                }
            }
            rest::RestOptionKind::Dig => {
                let relic = self.pull_player_relic(None, false);
                self.finish_rest_option(index);
                self.obtain_event_relic(relic)?;
            }
            rest::RestOptionKind::Lift => {
                if !rest::execute_lift(self.run_ctx_mut()) {
                    return Err("Girya cannot lift");
                }
                self.finish_rest_option(index);
            }
            rest::RestOptionKind::Cook => {
                let candidates = rest::removable_indices(self.run_ctx());
                if candidates.len() < 2 {
                    return Err("not enough removable cards to cook");
                }
                self.run_choice = Some(RunDeckChoice {
                    kind: RunDeckChoiceKind::Cook { rest_option: index },
                    candidates,
                    selected: Vec::new(),
                });
            }
            rest::RestOptionKind::Clone => {
                let _ = rest::execute_clone(self.run_ctx_mut());
                self.finish_rest_option(index);
            }
            rest::RestOptionKind::Kindle => {
                if !rest::execute_kindle(self.run_ctx_mut()) {
                    return Err("Pumpkin Candle missing");
                }
                self.finish_rest_option(index);
            }
            rest::RestOptionKind::Hatch => {
                self.remove_relic_from_bags(RelicId::Byrdpip)?;
                // C# Byrdpip transforms every deck egg before rest completion.
                shop::attach_relic(self.run_ctx_mut(),RelicId::Byrdpip);
                self.apply_byrdpip_pickup()?;
                self.finish_rest_option(index);
            }
            rest::RestOptionKind::Evolve => {
                if !rest::execute_evolve(self.run_ctx_mut(), crate::combat::PLAYER)? {
                    return Err("rest evolve unavailable");
                }
                self.finish_rest_option(index);
            }
            rest::RestOptionKind::Restore => {
                rest::execute_restore(&mut self.run_ctx_mut().relics, crate::combat::PLAYER);
                self.finish_rest_option(index);
            }
        }
        Ok(())
    }

    pub(super) fn generate_rest_heal_rewards(&mut self) {
        // Frozen r7 builds these pending rewards in relic order, and populates
        // them in that order before sorting the visible reward container.
        let relics: Vec<RelicId> = self.run_ctx().owned_relics(crate::combat::PLAYER).map(|r| r.id).collect();
        self.reward = RewardState::default();
        for relic in relics {
            match relic {
                RelicId::TinyMailbox => {
                    for _ in 0..2 {
                        let Some(potion) = self.roll_potion() else { return; };
                        self.reward.items.push(RewardItem {
                            kind: RewardItemKind::Potion(potion),
                            consumed: false,
                            skippable: true,
                            skip_completes: true,
                            add_injury_after: false,
                            neows_bones_final: false,
                        });
                    }
                }
                RelicId::DreamCatcher => {
                    let mut chosen = ArrayVec::<CardId, 3>::new();
                    let mut cards = ArrayVec::<Card, 4>::new();
                    for _ in 0..3 {
                        let rarity = self.roll_card_rarity(RoomType::RestSite);
                        let Some(card) = self.generate_reward_card(rarity, &chosen) else {
                            return;
                        };
                        chosen.push(card.id);
                        cards.push(card);
                    }
                    self.apply_card_reward_relic_hooks(&mut cards, true);
                    self.reward.items.push(RewardItem {
                        kind: RewardItemKind::Card {
                            cards,
                            closed: false,
                            // C# DreamCatcher.cs:22 uses ForRoom(Monster), not RestSite.
                            reroll: Some(CardRewardRerollOptions::Encounter(RoomType::Monster)),
                            progress: Default::default(),
                        },
                        consumed: false,
                        skippable: true,
                        skip_completes: true,
                        add_injury_after: false,
                        neows_bones_final: false,
                    });
                }
                _ => {}
            }
        }
        self.reward.active = None;
        self.advance_rewards();
    }

    pub(super) fn enter_rest_site(&mut self) -> Result<(), &'static str> {
        self.run_choice = None;
        let run = if let Some(combat) = self.combat.as_mut() {
            &mut combat.run
        } else {
            self.run.as_mut().expect("run context")
        };
        rest::generate(&mut self.rest, run);
        self.phase = RunPhase::RestSite;
        self.unported = None;
        Ok(())
    }
}
