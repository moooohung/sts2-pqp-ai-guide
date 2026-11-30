use super::{LiveCardFacts, RowSpan};
use crate::card::{Card, MAX_CARD_VARS};
use crate::obs::{ObsBuffers, ObsError};
use crate::tables::{CardId, KEYWORD_NAMES, VarKey};
use arrayvec::ArrayVec;
use core::cmp::Ordering;

fn mutation_var_name(key: VarKey) -> Option<&'static str> {
    match key {
        VarKey::ExtraDamage | VarKey::CalcBase | VarKey::Increase | VarKey::Repeat | VarKey::Gold => Some(key.name()),
        _ => None,
    }
}

pub(super) fn public_mutation_vars(card: &Card) -> ArrayVec<(&'static str, i32), { MAX_CARD_VARS + 2 }> {
    let mut vars: ArrayVec<_, { MAX_CARD_VARS + 2 }> = card.vars.iter()
        .filter_map(|&(key, value)| mutation_var_name(key).map(|name| (name, value))).collect();
    // Frozen status.make_shiv supplies calc_base=0/calc_extra=1 for both upgrades.
    // Only calc_base is in the wire vocabulary; neither belongs in gameplay.
    if card.id == CardId::Shiv && !vars.iter().any(|(name, _)| *name == "calc_base") {
        vars.push(("calc_base", 0));
    }
    if card.cv.frantic_escape_cost_increase != 0 {
        vars.push(("cost_increase", card.cv.frantic_escape_cost_increase));
    }
    vars.sort_unstable_by_key(|(name, _)| *name);
    vars
}

fn keyword_names(bits: u16) -> impl Iterator<Item = &'static str> {
    KEYWORD_NAMES.iter().enumerate().filter_map(move |(i, name)| ((bits & (1u16 << i)) != 0).then_some(*name))
}

// The legacy wire sorts decimal text ("10" before "2"), not integer amounts.
fn decimal_text(value: i32) -> ([u8; 12], usize) {
    let mut out = [0u8; 12];
    let negative = value < 0;
    let mut n = value.unsigned_abs();
    let mut pos = out.len();
    if n == 0 {
        pos -= 1;
        out[pos] = b'0';
    } else {
        while n > 0 {
            pos -= 1;
            out[pos] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    }
    if negative {
        pos -= 1;
        out[pos] = b'-';
    }
    (out, pos)
}

fn compare_decimal_text(a: i32, b: i32) -> Ordering {
    let (ab, ai) = decimal_text(a);
    let (bb, bi) = decimal_text(b);
    ab[ai..].cmp(&bb[bi..])
}

fn compare_dynamic_vars(a: &Card, b: &Card) -> Ordering {
    let av = public_mutation_vars(a);
    let bv = public_mutation_vars(b);
    for (x, y) in av.iter().zip(&bv) {
        let order = x.0.cmp(y.0).then_with(|| compare_decimal_text(x.1, y.1));
        if order != Ordering::Equal { return order; }
    }
    av.len().cmp(&bv.len())
}

fn single_enchantment(card: &Card) -> (&'static str, i32) {
    if card.enchantments.len() == 1 {
        (card.enchantments[0].0.name(), card.enchantments[0].1)
    } else {
        ("", 0)
    }
}

pub fn compare_card_semantics(a: &Card, b: &Card) -> Ordering {
    let ae = single_enchantment(a);
    let be = single_enchantment(b);
    a.id.name()
        .cmp(b.id.name())
        .then_with(|| a.card_type.name().cmp(b.card_type.name()))
        .then_with(|| (a.upgraded as u8).cmp(&(b.upgraded as u8)))
        .then_with(|| ae.0.cmp(be.0))
        .then_with(|| ae.1.cmp(&be.1))
        .then_with(|| (if a.bound { "bound" } else { "" }).cmp(if b.bound { "bound" } else { "" }))
        .then_with(|| i32::from(a.bound).cmp(&i32::from(b.bound)))
        .then_with(|| keyword_names(a.keywords).cmp(keyword_names(b.keywords)))
        .then_with(|| compare_dynamic_vars(a, b))
}

pub(super) fn write_card_row(
    buffers: &mut ObsBuffers<'_>, card: &Card, pile: &'static str,
    ordered_slot: Option<usize>, live: Option<LiveCardFacts>,
) -> Result<RowSpan, ObsError> {
    let start = buffers.state_rows();
    let row = buffers.push_state("card")?;
    buffers.state_token_named(row, 0, "card_id", card.id.name())?;
    // The frozen DTO publishes PascalCase card/target strings against an uppercase vocabulary.
    buffers.state_token(row, 1, 0);
    buffers.state_token(row, 2, 0);
    buffers.state_token_named(row, 3, "pile", pile)?;
    buffers.state_scalar(row, 0, ordered_slot.unwrap_or(0) as i32, 10.0, ordered_slot.is_some());
    buffers.state_scalar(row, 1, i32::from(card.upgraded), 3.0, true);
    if let Some(facts) = live {
        buffers.state_scalar(row, 2, facts.energy_cost, 5.0, true);
        buffers.state_scalar(row, 3, facts.star_cost, 5.0, true);
    }
    let enchantment = single_enchantment(card);
    buffers.state_scalar(row, 4, enchantment.1, 5.0, true);
    buffers.state_scalar(row, 5, card.observation_affliction_amount(), 5.0, true);
    buffers.state_bool(row, 0, card.upgraded);
    buffers.state_bool(row, 1, live.is_some_and(|facts| facts.playable));
    buffers.state_bool(row, 2, live.is_some_and(|_| card.x_cost));
    buffers.state_bool(row, 3, live.is_some_and(|_| card.star_x));
    buffers.state_bool(row, 4, true);
    buffers.state_bool(row, 5, true);
    buffers.state_bool(row, 6, true);

    let mut enchantments = card.enchantments.clone();
    enchantments.sort_unstable_by_key(|(name, _)| *name);
    for &(name, amount) in &enchantments {
        let child = buffers.push_state("enchantment")?;
        buffers.state_token_named(child, 0, "enchantment", name.name())?;
        buffers.state_token_named(child, 1, "pile", pile)?;
        buffers.state_scalar(child, 0, amount, 5.0, true);
    }
    for &(name, value) in &public_mutation_vars(card) {
        let child = buffers.push_state("dynamic_var")?;
        buffers.state_token_named(child, 0, "dynamic", name)?;
        buffers.state_token_named(child, 1, "pile", pile)?;
        buffers.state_token_named(child, 2, "card_id", card.id.name())?;
        // Captured int1 kernels_4.rs:1173-1178 / funcs_27.rs:1843:
        // division, sqrt and log are f64; publish f32 only at the end.
        let x = value as f64 / 10.0;
        let ax = x.abs();
        let magnitude = (ax + (ax * ax + 1.0).sqrt()).ln();
        let smooth = (if x < 0.0 { -magnitude } else { magnitude }) as f32;
        buffers.state_tail_value(child, 0, smooth);
        buffers.state_tail_value(child, 1, smooth);
    }
    Ok(RowSpan { start, end: buffers.state_rows(), valid: true })
}
