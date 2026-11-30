use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/Byrdpip.cs:64-71: PlayerCmd.AddPet(Owner).
            combat.summon_event_pet(owner, RelicId::Byrdpip);
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(card) = ev { after_card_played(combat, r, card); }
        },
        _ => {},
    },
    ..DEFAULT
};

fn after_card_played(c: &mut Combat, index: usize, card: KRef) {
    let relic = &mut c.run.relics[index];
    let card = &c.cards[card as usize];
    if card.owner == relic.owner
        && card.id == CardId::ByrdSwoop && relic.counter < 6 { relic.counter += 1; }
}
