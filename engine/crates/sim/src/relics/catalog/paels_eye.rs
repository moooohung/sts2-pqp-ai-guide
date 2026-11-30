use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCardPlayed => {
            if let Ev::Card(k) = ev && combat.cards[k as usize].owner == owner
                && !combat.pending_play.last().is_some_and(|p| p.is_auto) {
                combat.run.relics[r].flag2 = true;
            }
        },
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].flag2 = false;
            // WasOwnerPartOfLastPlayerTurn; counter3 stores its negation.
            combat.run.relics[r].counter3 = i32::from(!combat.is_player_taking_turn(owner));
        },
        Hook::BeforeTurnEndEarly if ev.is_player_side() && combat.is_player_taking_turn(owner) && !combat.run.relics[r].flag1 && !combat.run.relics[r].flag2 => {
            // relic fire: relics/shop_event.py:2508-2518
            let cards: ArrayVec<KRef, MAX_HAND_SIZE> = combat.players[owner].hand.iter().copied().collect();
            for k in cards {
                if let Some(i) = combat.players[owner].hand.iter().position(|&q| q == k) {
                    combat.players[owner].hand.remove(i);
                    combat.players[owner].exhaust.push(k);
                    combat.fire_after_card_changed_piles(k, PileKind::Hand, None);
                    combat.fire_after_card_exhausted(k);
                }
            }
        },
        Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].flag2 = false;
            combat.run.relics[r].counter3 = 0;
        },
        _ => {},
    },
    observes_skipped_turns: true,
    extra_turn: |c, r| {
        let relic = &c.run.relics[r];
        (!relic.flag1 && !relic.flag2 && relic.counter3 == 0).then_some(true)
    },
    after_extra_turn: |c, r| c.run.relics[r].flag1 = true,
    ..DEFAULT
};
