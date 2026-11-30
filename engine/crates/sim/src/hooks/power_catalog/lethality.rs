use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // LethalityPower.ModifyDamageMultiplicative: first Attack start only, excluding
    // replay iterations; the source card's owner, not the dealer, owns this bonus.
    damage_multiplicative: Some(|combat, p, owner, _, _, props, source_card, _| {
        let amount = combat.pw_amount(p);
        let boosted = props.is_powered_attack() && source_card.is_some_and(|k| {
            if combat.cards[k as usize].owner != owner { return false; }
            // LethalityPower.cs:39: only a real executing CardPlay counts.
            let in_play = combat.players[owner].play.contains(&k)
                && combat.pending_play.iter().any(|f| f.card == k);
            if in_play && combat.pending_play.iter().any(|f|
                f.card == k && f.play_count - f.remaining > 1)
            { return false; }
            combat.hist.attack_starts_this_turn[owner as usize] <= i32::from(in_play)
        });
        if boosted { 1.0 + amount as f64 / 100.0 } else { 1.0 }
    }),
    untargeted_mul: Untargeted::Query,
    ..DEFAULT
};
