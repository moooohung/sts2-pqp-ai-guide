//! Original C# reward flows → existing native actions, not a new action space.
//! Audited game 0861bfa1: Rewards/CardReward.cs::OnSelect opens a selector and
//! awaits its choice; Reward.cs::SelectUnsynchronized then removes the reward.
//! These rules identify
//! candidate folds only: callers must still replay and compare the resulting
//! native-boundary checkpoint before admitting a sample.
use sts2_native_obs::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardIdentity {
    pub id: String,
    pub upgrade: u32,
}
impl CardIdentity {
    /// CardInfo.entry is the original ModelId.Entry. Native/r7 enum names
    /// disambiguate power-colliding classes with `_CARD` (e.g. JugglingCard);
    /// those internal aliases must not become checkpoint divergences.
    pub fn from_sim(card: &sts2_sim::card::Card) -> Result<Self,FoldError> {
        let info=sts2_sim::tables::card_info(card.id,card.upgraded)
            .ok_or(FoldError::UnknownCardIdentity)?;
        Ok(Self {id:info.entry.to_owned(),upgrade:u32::from(card.upgraded)})
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoldError {
    MissingChoice,
    SeatMismatch,
    ParentMismatch,
    OfferedIdentityMismatch,
    InvalidForcedSelector,
    UnknownCardIdentity,
}
impl FoldError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::MissingChoice => "FOLD_MISSING_REWARD_CHOICE",
            Self::SeatMismatch => "FOLD_SEAT_MISMATCH",
            Self::ParentMismatch => "FOLD_PARENT_MISMATCH",
            Self::OfferedIdentityMismatch => "FOLD_OFFER_IDENTITY_MISMATCH",
            Self::InvalidForcedSelector => "FOLD_NOT_FORCED_SELECTOR",
            Self::UnknownCardIdentity => "FOLD_UNKNOWN_CARD_IDENTITY",
        }
    }
}

/// Cards/Headbutt.cs::OnPlay selects one from Discard. Commands/CardSelectCmd.cs
/// ::FromCombatPile returns the full offered list automatically for 0 cards,
/// or for <= MinSelect with no manual confirmation. Headbutt's minimum is 1.
/// Such a forced selector child folds into its parent PlayCard, but only if
/// the recorded result is exactly that offered list (including identities).
pub fn fold_forced_headbutt(discard: &[CardIdentity], selected: &[CardIdentity])
    -> Result<(),FoldError>
{
    if discard.len()<=1 && selected==discard { Ok(()) }
    else { Err(FoldError::InvalidForcedSelector) }
}

/// Selector data captured by the game, never inferred from a deck delta or
/// from absence of a child row (historical remote-seat v1 rows omit choices).
pub struct CardRewardChoice {
    pub seq: u32,
    pub parent_seq: u32,
    pub seat: u8,
    pub index: u32,
    pub offered: Vec<CardIdentity>,
    pub chosen: CardIdentity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RewardFold {
    pub seat: u8,
    pub command: Command,
    pub consumed_sequences: Vec<u32>,
    /// Async parent completion is AFTER its child selector. Compare the
    /// parent's after checkpoint, not the child's pre-acquisition checkpoint.
    pub checkpoint_seq: u32,
}

/// OpenReward(card) + its authenticated PickCard child → the pick MpTakeCard(index),
/// replayed after the MpOpenCardReward that opens the card screen.
/// No mutable inventory, RNG, or other original input may be repaired here.
pub fn fold_card_reward(open_seq: u32, seat: u8, choice: Option<&CardRewardChoice>)
    -> Result<RewardFold, FoldError>
{
    let choice = choice.ok_or(FoldError::MissingChoice)?;
    if choice.seat != seat { return Err(FoldError::SeatMismatch); }
    if choice.parent_seq != open_seq || choice.seq <= open_seq {
        return Err(FoldError::ParentMismatch);
    }
    if choice.offered.get(choice.index as usize) != Some(&choice.chosen) {
        return Err(FoldError::OfferedIdentityMismatch);
    }
    Ok(RewardFold { seat, command: Command::MpTakeCard { index: choice.index },
        consumed_sequences: vec![open_seq, choice.seq], checkpoint_seq: open_seq })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forced_headbutt_does_not_suppress_a_real_selection() {
        assert_eq!(fold_forced_headbutt(&[],&[]),Ok(()));
        let card=CardIdentity{id:"STRIKE_IRONCLAD".into(),upgrade:0};
        assert_eq!(fold_forced_headbutt(&[card.clone()],&[card.clone()]),Ok(()));
        assert_eq!(fold_forced_headbutt(&[card],&[]),Err(FoldError::InvalidForcedSelector));
    }
}
