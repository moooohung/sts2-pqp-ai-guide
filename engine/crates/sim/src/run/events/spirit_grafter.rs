use super::EventEffect;
use crate::tables::CardId;

use crate::run::event_vars::spirit_grafter as v;

pub(crate) const REJECTION_DAMAGE: i32 = v::REJECTION_HP_LOSS;

pub(crate) fn accept() -> [EventEffect; 2] {
    [EventEffect::Heal(v::LET_IT_IN_HEAL_AMOUNT), EventEffect::AddCard(CardId::Metamorphosis)]
}
