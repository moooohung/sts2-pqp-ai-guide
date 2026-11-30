use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/GhostSeed.cs AfterRoomEntered: Owner's AllCards.
            let cards = combat.pile_cards(owner);
            for k in cards {
                combat.relic_ghost_seed(owner, k);
            }
        },
        Hook::AfterCardEnteredCombat => {
            if let Ev::Card(k) = ev {
                combat.relic_ghost_seed(owner, k);
            }
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_ghost_seed(&mut self, owner: CId, k: KRef) {
        let card = &mut self.cards[k as usize];
        if card.owner == owner
            && card.rarity == CardRarity::Basic
            && (card.has_tag(CardTag::Strike) || card.has_tag(CardTag::Defend))
            && !card.is_ethereal()
        {
            card.keywords |= KW_ETHEREAL;
        }
    }
}
