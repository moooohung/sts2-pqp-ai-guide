use super::*;
use crate::run::{event_vars, potion_pools};

impl RunManager {
    pub(super) fn choose_crystal_sphere(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        if event.crystal.is_none() {
            let picks = if option_id.is(EventOptionId::CrystalSphereInitialUncoverFuture) {
                let cost = event.ints[0];
                if self.run_ctx().gold < cost {
                    self.current_event = Some(event);
                    return Err("crystal sphere insufficient gold");
                }
                self.apply_event_effect(EventEffect::LoseGold(cost))?;
                event_vars::crystal_sphere::UNCOVER_FUTURE_PROPHESIZE_COUNT
            } else {
                self.add_card_to_deck(CardId::Debt)?;
                event_vars::crystal_sphere::PAYMENT_PLAN_COUNT
            };
            event.crystal = Some(SphereState::new(&mut event.rng, picks));
        } else {
            let curses = event.crystal.as_mut().unwrap().click(option_id)?;
            for _ in 0..curses {
                self.add_card_to_deck(CardId::Doubt)?;
            }
        }
        if event.crystal.as_ref().unwrap().picks_remaining > 0 {
            event.options.replace_sphere(event.crystal.as_ref().unwrap().options());
            self.current_event = Some(event);
            self.phase = RunPhase::Event;
            return Ok(());
        }

        let revealed = event.crystal.as_ref().unwrap().revealed_rewards();
        // C# OneOffSynchronizer.OfferCrystalSphereRewards materializes all
        // ToReward calls before RewardsSet populates any reward. Potion
        // construction draws immediately; relic/card/gold Populate draws
        // must therefore follow every potion draw, even for mixed loot.
        let mut potions = Vec::new();
        for kind in &revealed {
            if let SphereItemKind::Potion(rarity) = kind {
                let pool: Vec<PotionId> = potion_pools::cards(self.character)
                    .ok_or("crystal sphere potion pool missing")?
                    .into_iter()
                    .filter(|id| POTION_INFO[id.index()].rarity == *rarity)
                    .collect();
                if pool.is_empty() {
                    self.current_event = Some(event);
                    return Err("crystal sphere potion pool exhausted");
                }
                potions.push(pool[event.rng.choice_index(pool.len())]);
            }
        }
        let mut potions = potions.into_iter();
        self.reward = RewardState::default();
        self.reward.stay_in_container = true;
        for kind in revealed {
            match kind {
                SphereItemKind::Gold(amount) => {
                    // SphereGoldReward.Populate consumes event RNG even for
                    // a fixed range, then GoldReward auto-selects before UI.
                    let amount = event.rng.next_int(amount as i64, amount as i64) as i32;
                    treasure::gain_gold(self.run_ctx_mut(), amount);
                }
                SphereItemKind::Relic => {
                    let roll = event.rng.next_float(1.0);
                    let rarity = if roll < 0.5 { 0 } else if roll < 0.83 { 1 } else { 2 };
                    let relic = self.pull_player_relic(Some(rarity), false);
                    self.reward.items.push(RewardItem {
                        kind: RewardItemKind::Relic(relic),
                        consumed: false,
                        skippable: true,
                        skip_completes: true,
                        add_injury_after: false,
                        neows_bones_final: false,
                    });
                }
                SphereItemKind::Potion(_) => {
                    let potion = potions.next().ok_or("crystal sphere potion missing")?;
                    self.reward.items.push(RewardItem {
                        kind: RewardItemKind::Potion(potion),
                        consumed: false,
                        skippable: true,
                        skip_completes: true,
                        add_injury_after: false,
                        neows_bones_final: false,
                    });
                }
                SphereItemKind::Card(rarity) => {
                    let item = self.make_crystal_sphere_card_reward(&mut event.rng, rarity)?;
                    self.reward.items.push(item);
                }
                SphereItemKind::Curse => unreachable!(),
            }
        }
        self.reward.sphere_rng = Some(event.rng);
        self.current_event = None;
        if self.reward.items.is_empty() {
            self.phase = RunPhase::MapChoice;
        } else {
            self.reward.active = None;
            self.phase = RunPhase::CardReward;
            self.advance_rewards();
        }
        Ok(())
    }
}
