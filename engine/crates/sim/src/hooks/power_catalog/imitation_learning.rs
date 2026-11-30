use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# ImitationLearningPower.AfterCardPlayed: remove the pending pair
    // and decrement this instance before recursively autoplaying its clone.
    after_card_played: Some(|combat, p, owner, k| {
        if let Some(i) = combat.imitation_clones.iter().position(|&(power, card, _)| power == p && card == k) {
            let (_, _, clone) = combat.imitation_clones.remove(i);
            // ImitationLearningPower.cs:89: decrement only if Hook.ShouldPlay allows it.
            let allowed = combat.powers_allow_card_play(clone) && (0..combat.run.relics.len())
                .all(|r| combat.relic_should_play(r, combat.run.relics[r].owner, clone) != Some(false));
            if allowed { combat.modify_power_instance(p, -1, None, None); }
            combat.auto_play_card(clone, None, false);
        }
    }),
    // C# ImitationLearningPower.BeforeCardPlayed: clone before OnPlay,
    // only for the first play in a series, and for this watched player.
    before_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        let Some(player) = combat.powers[p as usize].target else {
            combat.unported("ImitationLearning power without PlayerTarget");
            return;
        };
        if player == combat.cards[k as usize].owner
            && combat.cards[k as usize].card_type == CardType::Power
            && combat.pending_play.last().is_some_and(|f|
                f.card == k && f.remaining == f.play_count)
        {
            let mut clone = combat.create_clone(k);
            clone.owner = owner; // C# CardModel.CreateCloneForPlayer
            let q = combat.cards.len() as KRef;
            combat.card_hook_mask |= CARD_HOOKS[clone.id.index()];
            combat.cards.push(clone);
            combat.imitation_clones.push((p, k, q));
        }
    }),
    ..DEFAULT
};
