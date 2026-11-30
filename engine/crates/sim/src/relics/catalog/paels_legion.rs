use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/PaelsLegion.cs:129/221: add Owner's pet.
            combat.summon_event_pet(owner, RelicId::PaelsLegion);
        },
        Hook::AfterCardPlayed => {
            // Models/Relics/PaelsLegion.cs:173: only the affected CardPlay.
            if let Ev::Card(k) = ev && combat.run.relics[r].card == Some(k) {
                combat.run.relics[r].card = None;
                combat.run.relics[r].counter = 2;
            }
        },
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // Models/Relics/PaelsLegion.cs:187: participating Owner's cooldown.
            combat.run.relics[r].counter -= 1;
        },
        Hook::AfterCombatEnd => {
            combat.run.relics[r].counter = 0;
            combat.run.relics[r].card = None;
        },
        _ => {},
    },
    // Models/Relics/PaelsLegion.cs:155: positive affected CardPlay.
    after_modifying_block: |combat, r, card| if combat.run.relics[r].counter <= 0 && combat.active_card.is_some() && combat.run.relics[r].card.is_none_or(|k| Some(k) == card) {
        combat.run.relics[r].card = card;
    },
    block_multiplicative: |combat, r, owner, props, card| {
        // Models/Relics/PaelsLegion.cs:134: cardSource.Owner, NOT target.
        // PaelsLegion.cs:149: only the affected play (or none yet) doubles.
        if card.is_some_and(|k| combat.cards[k as usize].owner == owner)
            && combat.run.relics[r].counter <= 0
            && props.is_card_or_monster_move()
            && combat.run.relics[r].card.is_none_or(|a| Some(a) == card)
        {
            2.0
        } else {
            1.0
        }
    },
    ..DEFAULT
};
