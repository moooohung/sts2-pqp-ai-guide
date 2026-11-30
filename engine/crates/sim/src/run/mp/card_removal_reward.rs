//! CardRemovalReward (ForbiddenGrimoirePower's CombatRoom extra reward, RewardsSetIndex 7):
//! its NRewardButton runs CardRemovalReward.OnSelect -> RewardSynchronizer.DoUnsyncedCardRemoval
//! (CardRemovalReward.cs:36-40, RewardSynchronizer.cs:318-331), a deck selection for removal
//! of one card with Cancelable and RequireManualConfirmation.
use super::{MpRun,MpPhase,RewardOverlay};
impl MpRun {
    /// NRewardButton on `card_removals[reward]`: opens the deck removal screen.
    pub fn open_card_removal_reward(&mut self,net:u64,seat:usize,reward:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        if self.phase!=MpPhase::Rewards{return Err("not at rewards");}
        let row=self.reward_buttons(seat)?;
        if row.completed||row.card_removals.get(reward)!=Some(&false){return Err("card removal reward unavailable");}
        self.rewards.as_mut().unwrap()[seat].overlay=Some(RewardOverlay::CardRemoval(reward));
        Ok(())
    }

    /// The open removal screen's cards: CardSelectCmd.FromDeckForRemoval offers the
    /// removable deck cards.
    pub fn card_removal_screen(&self,seat:usize)->Option<Vec<u32>>{
        if self.phase!=MpPhase::Rewards{return None;}
        let reward=self.rewards.as_ref()?.get(seat)?;
        let Some(RewardOverlay::CardRemoval(_))=reward.overlay else{return None;};
        let deck=&self.roster.player(seat)?.deck;
        Some(super::super::manager::RunManager::removable_card_indices(deck).into_iter()
            .map(|i|deck[i].instance_id).collect())
    }

    /// The selected card confirmed: CardPileCmd.RemoveFromDeck and OnSelect returns true.
    /// `None` cancels: OnSelect returns false, the screen closes and the reward stays.
    pub fn select_card_removal_reward(&mut self,net:u64,seat:usize,instance:Option<u32>)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        let cards=self.card_removal_screen(seat).ok_or("card removal screen not open")?;
        let Some(RewardOverlay::CardRemoval(reward))=self.rewards.as_ref().unwrap()[seat].overlay else{unreachable!()};
        if let Some(id)=instance {
            if !cards.contains(&id){return Err("invalid removal card");}
            let p=self.roster.player_mut(seat).unwrap();
            let index=p.deck.iter().position(|c|c.instance_id==id).ok_or("removal card missing")?;
            if p.deck[index].id==crate::tables::CardId::SpoilsMap {
                return Err("unported Spoils Map removal callback");
            }
            p.remove_deck_card(index);
            self.rewards.as_mut().unwrap()[seat].card_removals[reward]=true;
        }
        self.rewards.as_mut().unwrap()[seat].overlay=None;
        Ok(())
    }
}
