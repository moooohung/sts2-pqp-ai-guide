//! Chest opening, relic selection, quest payment and room exit.

use super::*;

impl RunManager {
    pub(super) fn enter_treasure(&mut self) -> Result<(), &'static str> {
        self.treasure_relic = if treasure::should_generate(self.run_ctx()) {
            Some(self.pull_shared_treasure_relic())
        } else {
            None
        };
        self.phase = RunPhase::Treasure;
        self.treasure_opened = false;
        self.unported = None;
        Ok(())
    }

    /// NTreasureRoom's chest button (OnChestButtonReleased -> OpenChest, NTreasureRoom.cs:203-245):
    /// DoNormalRewards -> OneOffSynchronizer.DoTreasureRoomRewards pays the chest gold and the
    /// Spoils Map quest (OneOffSynchronizer.cs:112-127; nothing when ShouldGenerateTreasure is
    /// false), then the relic buttons and the solo Skip are offered. With no relic the picking
    /// finishes at once and the room's Proceed is enabled (NTreasureRoom.cs:249-255).
    pub(super) fn open_treasure_chest(&mut self) -> Result<(), &'static str> {
        if self.options.legacy_reward_modals || self.treasure_opened { return Err("treasure chest already open"); }
        self.treasure_opened = true;
        let Some(id) = self.treasure_relic else { return Ok(()); };
        let _ = treasure::chest_gold(self.run_ctx_mut(), id);
        self.pay_treasure_spoils_map();
        Ok(())
    }

    /// Takes (`take`) or skips the open chest's relic (the frozen r7 wire also opens the chest
    /// here). Skip: NTreasureRoom.OnProceedButtonPressed (IsSkip) -> SkipRelicLocally ->
    /// TreasureRoomRelicSynchronizer.OnPicked(null) with one player only marks
    /// the room skipped: the relic, already pulled from the bag on room entry
    /// (BeginRelicPicking), is not obtained; the solo Skip also opens the map
    /// (ProceedFromTerminalRewardsScreen, NTreasureRoom.cs:176-191). Taking the relic finishes the
    /// picking, after which the room's Proceed is enabled (NTreasureRoom.cs:249-255,
    /// `proceed_treasure`); the frozen r7 wire goes straight to the map.
    pub(super) fn collect_treasure(&mut self, take: bool) -> Result<(), &'static str> {
        let legacy = self.options.legacy_reward_modals;
        if !legacy && !self.treasure_opened { return Err("treasure chest not opened"); }
        if !legacy && self.treasure_relic.is_none() { return Err("treasure relic picking finished"); }
        let Some(id) = self.treasure_relic.take() else {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        };
        // OneOffSynchronizer.DoTreasureRoomRewards pays gold on chest open,
        // before the reward relic is selected and obtained.
        if legacy { let _ = treasure::chest_gold(self.run_ctx_mut(), id); }
        if take {
            // TreasureRoomRelicSynchronizer.AwardRelics StableShuffles the
            // (here empty) unvoted relic list; 0.113.0 UnstableShuffle still
            // draws the child seed. A solo skip never reaches AwardRelics.
            self.run_ctx_mut().rngs.treasure_room.shuffle(&mut Vec::<usize>::new());
            self.obtain_event_relic(id)?;
            if self.unported.is_some() {
                return Ok(());
            }
        }
        if legacy { self.pay_treasure_spoils_map(); }
        if legacy || !take { self.phase = RunPhase::MapChoice; }
        Ok(())
    }

    /// NTreasureRoom.OnProceedButtonPressed (not Skip) once the relic picking has finished:
    /// ProceedFromTerminalRewardsScreen opens the map (RunManager.cs:1165-1185).
    pub(super) fn proceed_treasure(&mut self) -> Result<(), &'static str> {
        if self.options.legacy_reward_modals || !self.treasure_opened || self.treasure_relic.is_some() {
            return Err("treasure proceed not enabled");
        }
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    pub(super) fn pay_treasure_spoils_map(&mut self) {
        // C# OneOffSynchronizer.DoTreasureRoomRewards / TryHandleSpoilsMap:
        // chest gold precedes the quest payout, and a marked current point is
        // required (a quest added after map generation does not mark it).
        let spoils: Vec<u32> = self.run_ctx().deck.iter()
            .filter(|card| card.id == CardId::SpoilsMap)
            .map(|card| card.instance_id).collect();
        let marked = self.acts[self.current_act].map.as_ref().unwrap()
            .points[self.current_point as usize].spoils_quests.iter()
            .any(|instance| spoils.contains(instance));
        if marked {
            // SpoilsMap.OnQuestComplete: gain modified gold, then remove this
            // exact card. BeforeCardRemoved clears its map quest registration.
            for instance in spoils {
                treasure::gain_gold(self.run_ctx_mut(), 600);
                self.run_ctx_mut().retain_run_deck_cards(|card| card.instance_id != instance);
            }
            self.acts[self.current_act].map.as_mut().unwrap()
                .points[self.current_point as usize].spoils_quests.clear();
        }
    }
}
