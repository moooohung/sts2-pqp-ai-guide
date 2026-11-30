use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    block_additive: Some(|c, p, _, _, props, card, play, _| bonus(c, p, props, card, play)),
    after_real_block_query: Some(|c, p, props, card, play| {
        if bonus(c, p, props, card, play) != 0 { c.powers[p as usize].vars[2] = 1; }
    }),
    ..FOOL
};

// BeforeCardPlayed binds the power to one CardPlay; zero is a preview with no play identity.
fn bonus(c: &Combat, p: PRef, props: Props, card: Option<KRef>, play: i32) -> i32 {
    let Some(k) = card else { return 0 };
    let power = &c.powers[p as usize];
    if c.cards[k as usize].owner != power.owner || !props.is_powered_block() { return 0; }
    let bound = power.vars[0];
    if bound != 0 && play != bound { return 0; }
    if play == 0 {
        return if c.stretch_counts_card(k) { power.amount } else { 0 };
    }
    // StretchPower grants the amount it had when the bound play started (0.114.0).
    if bound == 0 { 0 } else { power.vars[1] }
}

impl Combat {
    /// StretchPower.GainsBlock also counts an enchantment that grants block (Adroit).
    pub(crate) fn stretch_counts_card(&self, k: KRef) -> bool {
        let card = &self.cards[k as usize];
        card_info(card.id, card.upgraded).is_some_and(|info| info.gains_block)
            || (card.id == crate::tables::CardId::SovereignBlade && self.power_amount(card.owner, PowerId::Parry) > 0)
            || crate::card::enchant::gains_block(card)
    }
}
