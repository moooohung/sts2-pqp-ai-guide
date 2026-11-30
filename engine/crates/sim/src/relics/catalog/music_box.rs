use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() => {
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].card = None;
        },
        Hook::BeforeCardPlayed => {
            // Models/Relics/MusicBox.cs BeforeCardPlayed: first Owner attack.
            if let Ev::Card(k) = ev
                && !combat.run.relics[r].flag1
                && combat.run.relics[r].card.is_none()
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].card = Some(k);
            }
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev && combat.run.relics[r].card == Some(k) {
                combat.run.relics[r].flag1 = true;
                combat.run.relics[r].card = None;
                let mut clone = combat.create_clone(k);
                clone.owner = owner;
                // C# MusicBox: CardCmd.ApplyKeyword(Ethereal) is an intrinsic keyword; it
                // survives Hex removal even when the source's Ethereal came from Hexed.
                clone.keywords |= KW_ETHEREAL;
                clone.cv.affliction_added_ethereal = false;
                let q = combat.cards.len() as KRef;
                combat.cards.push(clone);
                if combat.players[owner].hand.len() < MAX_HAND_SIZE {
                    combat.players[owner].hand.push(q);
                } else {
                    combat.players[owner].discard.push(q);
                }
                combat.fire_after_card_changed_piles(q, PileKind::None, None);
            }
        },
        Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].card = None;
        },
        _ => {},
    },
    ..DEFAULT
};
