use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_attack: Some(|combat, p, owner, attacker, _, props, _| {
        if attacker != Some(owner) || !props.is_powered_attack() {
            return;
        }
        // PainfulStabsPower.cs:34-63 groups ALL results in first-receiver
        // encounter order, then adds Amount Wounds per unblocked hit.
        let mut receivers: Vec<(CId, i32)> = Vec::new();
        for &crate::combat::AttackHit { receiver, unblocked, .. } in &combat.completed_attack_results {
            if !combat.players.is_player(receiver) { continue; }
            if let Some((_, hits)) = receivers.iter_mut().find(|(c, _)| *c == receiver) {
                *hits += i32::from(unblocked > 0);
            } else {
                receivers.push((receiver, i32::from(unblocked > 0)));
            }
        }
        for (receiver, hits) in receivers {
            // CardPileCmd.AddToCombatAndPreview:1065-1069 returns BEFORE
            // allocating cards when this attack killed the recipient.
            if combat.cr(receiver).is_dead() { continue; }
            for _ in 0..(hits * combat.powers[p as usize].amount).max(0) {
                let _ = combat.create_card_in_pile(receiver, CardId::Wound, false,
                    PileKind::Discard, PilePos::Bottom);
            }
        }
    }),
    ..DEFAULT
};
