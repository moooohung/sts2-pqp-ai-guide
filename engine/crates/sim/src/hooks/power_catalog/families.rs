use super::*;

// InterceptPower/TankPower.AfterRemoved: only this owner's linked protections.
pub(super) fn intercept_on_removed(combat: &mut Combat, p: PRef, owner: CId) {
    let linked = if combat.powers[p as usize].id == PowerId::Intercept { PowerId::Covered } else { PowerId::Guarded };
    let side = combat.cr(owner).side;
    let doomed: Vec<(CId, PRef)> = combat.all_creatures().into_iter()
        .filter(|&c| combat.cr(c).side == side)
        .flat_map(|c| combat.cr(c).power_list().into_iter().map(move |q| (c, q)))
        .filter(|&(_, q)| combat.powers[q as usize].id == linked && combat.powers[q as usize].applier == Some(owner))
        .collect();
    for (c, q) in doomed {
        if combat.cr(c).power_list().contains(&q) { combat.remove_power(c, q); }
    }
}

pub(super) fn vulnerable_tick_enemy_side(combat: &mut Combat, p: PRef) {
    let pw = &mut combat.powers[p as usize];
    if pw.skip_next_tick {
        pw.skip_next_tick = false;
    } else {
        pw.amount -= 1;
    }
}

// C# TemporaryDexterityPower.AfterSideTurnEnd (Fade/HelicalDart).
pub(super) fn fade_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    let amount = combat.pw_amount(p);
    let own_side = side == combat.cr(owner).side;
    if own_side {
        combat.remove_power(owner, p);
        combat.creature_apply_power(owner, PowerId::Dexterity, -amount, Some(owner), None, false, false);
    }
}

// C# CoveredPower/InterceptPower.AfterSideTurnEnd: enemy side only.
pub(super) fn covered_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    if side == Side::Enemy && combat.cr(owner).power_list().contains(&p) {
        combat.remove_power(owner, p);
    }
}

pub(super) fn temporary_strength_end(c: &mut Combat, p: PRef, owner: CId, side: Side) {
    if side == c.cr(owner).side {
        let power = &c.powers[p as usize];
        let delta = if Combat::is_temporary_strength_loss(power.id) { power.amount } else { -power.amount };
        c.remove_power(owner, p);
        c.creature_apply_power(owner, PowerId::Strength, delta, Some(owner), None, false, false);
    }
}

// SicEmPower / BorrowedTimePower.AfterSideTurnEnd remove on owner participation.
pub(super) fn sic_em_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    let own_side = side == combat.cr(owner).side;
    if own_side {
        combat.remove_power(owner, p);
    }
}

// powers/remaining_a.py:161-164, turn_effects.py:778-781
pub(super) fn anticipate_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    let amount = combat.pw_amount(p);
    let own_side = side == combat.cr(owner).side;
    if own_side {
        combat.creature_apply_power(owner, PowerId::Dexterity, -amount, Some(owner), None, false, false);
        combat.powers[p as usize].amount = 0;
    }
}

pub(super) fn corrosive_wave_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    let amount = combat.pw_amount(p);
    let own_side = side == combat.cr(owner).side;
    if own_side {
        combat.powers[p as usize].amount = 0;
    }
}

// C# FlankingPower/KnockdownPower.AfterSideTurnEnd: remove this instance
// when the owner's side finishes, not the applier's side.
pub(super) fn flanking_character_after_turn_end(combat: &mut Combat, p: PRef, owner: CId, side: Side) {
    let own_side = side == combat.cr(owner).side;
    if own_side {
        combat.remove_power(owner, p);
    }
}

// powers/card_play_effects.py:231-235, 516-520
pub(super) fn afterimage_before_card_played(combat: &mut Combat, p: PRef, owner: CId, k: KRef) {
    let id = combat.powers[p as usize].id;
    if combat.cards[k as usize].owner == owner {
        let amount = combat.pw_amount(p);
        combat.power_card_amount_set(owner, id, k, amount);
    }
}

// C# TemporaryStrengthPower.AfterPowerAmountChanged skips the fresh application.
pub(super) fn fade_after_power_amount_changed(combat: &mut Combat, p: PRef, owner: CId, target: CId, changed_id: PowerId, delta: i32, applier: Option<CId>, source: Option<KRef>) {
    let id = combat.powers[p as usize].id;
    if owner == target && changed_id == id && delta != combat.pw_amount(p) {
        combat.creature_apply_power(owner, PowerId::Dexterity, delta, applier, source, false, false);
    }
}

pub(super) fn temporary_strength_change(c: &mut Combat, p: PRef, owner: CId, target: CId,
    changed: PowerId, delta: i32, applier: Option<CId>, source: Option<KRef>) {
    let power = &c.powers[p as usize];
    if owner == target && changed == power.id && delta != power.amount {
        let sign = if Combat::is_temporary_strength_loss(power.id) { -1 } else { 1 };
        c.creature_apply_power(owner, PowerId::Strength, sign * delta, applier, source, false, false);
    }
}

// powers/card_play_effects.py:347-357, 961-970
pub(super) fn envenom_after_damage_given(combat: &mut Combat, p: PRef, owner: CId, target: CId, dealer: Option<CId>, damage: i32, _total_damage: i32, props: Props) {
    if dealer == Some(owner) && props.is_powered_attack() && damage > 0 {
        let amount = combat.pw_amount(p);
        // EnvenomPower.cs:24 / ConcoctPower.cs:25: null cardSource.
        combat.apply_power_from(target, PowerId::Poison, amount, Some(owner), None);
    }
}

// C# FlankingPower/KnockdownPower: exempt this instance's applier.
pub(super) fn flanking_damage_multiplicative(combat: &Combat, p: PRef, owner: CId, dealer: Option<CId>, target: Option<CId>, props: Props, _source_card: Option<KRef>, _fault: &mut Option<&'static str>) -> f64 {
    let amount = combat.pw_amount(p);
    if target != Some(owner) || !props.is_powered_attack()
        || dealer == combat.powers[p as usize].applier
    {
        1.0
    } else {
        amount as f64
    }
}
