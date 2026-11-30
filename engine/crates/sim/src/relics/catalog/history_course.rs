use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // C# CombatManager.RunAutoPrePlayPhase: after all setup, side hooks and orbs.
    mask: Mask::replace(&[Hook::AfterPlayerTurnStartEarly], &[Hook::AfterAutoPrePlayPhaseEntered]),
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterAutoPrePlayPhaseEntered => {
            // C# HistoryCourse.AfterAutoPrePlayPhaseEntered / HappenedLastPlayerTurn:
            // finished attacks only, original cards only, and this owner's previous turn.
            if let Ev::Creature(player) = ev && player == owner && combat.players[owner].turn_number > 1 {
                let previous = combat.players[owner].turn_number - 1;
                let card = combat.hist.finished_plays.iter().rev().find_map(|&(actor, turn, k)| {
                    let card = &combat.cards[k as usize];
                    (actor == owner && turn == previous && card.card_type == CardType::Attack && !card.cv.is_dupe).then_some(k)
                });
                if let Some(k) = card {
                    // C# CardModel.CreateDupe clones the original and removes Exhaust.
                    let iid = combat.run.new_card_id();
                    let mut dupe = combat.cards[k as usize].clone_with_id(iid);
                    dupe.owner = owner;
                    dupe.cv.is_dupe = true;
                    dupe.cv.dupe_of = Some(k);
                    dupe.keywords &= !KW_EXHAUST;
                    let copy = combat.cards.len() as KRef;
                    combat.cards.push(dupe);
                    combat.auto_play_card(copy, None, false);
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
