use crate::obs::{ObsBuffers, ObsError};
use crate::run::{ActMap, RunAction, RunActionKind as K, RunManager, RunPhase};

pub(super) fn write(run: &RunManager, action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    match run.phase() {
        RunPhase::RestSite => rest(action, slot, b)?,
        RunPhase::Shop => shop(action, slot, b)?,
        RunPhase::CardReward => reward(action, slot, b)?,
        RunPhase::Treasure => {
            // run_manager.py:1658-1662 and the parent encoder's relic identity.
            if action.kind != K::Collect { return Err(ObsError::UnsupportedState("treasure action is unported")); }
            b.candidate_token_named(slot, 0, "action_kind", "collect")?;
            if let Some(id) = action.relic_id { b.candidate_token_named(slot, 1, "relic_id", id.name())?; }
        }
        RunPhase::MapChoice => {
            if action.kind != K::Move { return Err(ObsError::UnsupportedState("map potion candidate is unported")); }
            map_candidate(run, action, slot, b)?;
        }
        _ => {
            b.candidate_token_named(slot, 0, "action_kind", "event_choice")?;
            b.candidate_token_named(slot, 1, "event_option_id", action.option_id.ok_or(ObsError::InvalidActionSlot)?)?;
            b.candidate_token_named(slot, 2, "event_id", "Neow")?;
            for bit in [10, 11, 12, 15] { b.candidate_bool(slot, bit, true); }
        }
    }
    b.set_model_eligible(slot, action.enabled);
    Ok(())
}

fn rest(action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    if action.kind != K::RestOption { return Err(ObsError::UnsupportedState("rest auxiliary action is unported")); }
    b.candidate_token_named(slot, 0, "action_kind", "rest_option")?;
    // structured_env.py:1428; run_manager.py:1597 publishes no heal_amount, hence zero.
    match action.option_id.ok_or(ObsError::InvalidActionSlot)? {
        "HEAL" => {
            b.candidate_token_named(slot, 3, "target_type", "SELF")?;
            b.candidate_scalar(slot, 4, 0, 50.0, true);
        }
        "SMITH" => {
            b.candidate_token_named(slot, 1, "action_kind", "choose")?;
            b.candidate_bool(slot, 2, true);
        }
        "HATCH" => b.candidate_token_named(slot, 1, "card_id", "BYRDONIS_EGG")?,
        "LIFT" => b.candidate_token_named(slot, 1, "relic_id", "GIRYA")?,
        "DIG" => b.candidate_token_named(slot, 1, "relic_id", "SHOVEL")?,
        "COOK" | "CLONE" | "KINDLE" => {}
        _ => return Err(ObsError::UnsupportedState("rest option identity is unported")),
    }
    Ok(())
}

fn item_token(action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    if let Some(id) = action.card_id { b.candidate_token_named(slot, 1, "card_id", id.name())?; }
    else if let Some(id) = action.relic_id { b.candidate_token_named(slot, 1, "relic_id", id.name())?; }
    else if let Some(id) = action.potion_id { b.candidate_token_named(slot, 1, "potion_id", id.name())?; }
    Ok(())
}

fn shop(action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    let kind = match action.kind {
        K::LeaveShop => "leave_shop", K::BuyCard => "buy_card", K::BuyRelic => "buy_relic",
        K::BuyPotion => "buy_potion", K::RemoveCard => "remove_card",
        _ => return Err(ObsError::UnsupportedState("shop auxiliary action is unported")),
    };
    b.candidate_token_named(slot, 0, "action_kind", kind)?;
    item_token(action, slot, b)?;
    // structured_env.py:1356-1359; relational routing removes only slot/index scalars 0/1.
    if let Some(price) = action.price { b.candidate_scalar(slot, 4, price, 500.0, true); }
    Ok(())
}

fn reward(action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    let kind = match action.kind {
        K::Skip => "skip", K::PickCard => "pick_card", K::SacrificeCardReward => "sacrifice_card_reward",
        K::PickCardBundle => "pick_card_bundle", K::SkipRewards => "skip_rewards", K::SkipPotion => "skip_potion",
        K::PickPotion => "pick_potion", K::SkipRelic => "skip_relic", K::PickRelicReward => "pick_relic_reward",
        K::OpenReward => "open_reward",
        // C# Rewards/SpecialCardReward.cs:77-84 selects the retained mutable card rather
        // than opening a normal offer. The r8-v1 action requires original-game evidence.
        K::PickSpecialCard => "pick_special_card",
        _ => return Err(ObsError::UnsupportedState("reward auxiliary action is unported")),
    };
    b.candidate_token_named(slot, 0, "action_kind", kind)?;
    if action.kind == K::PickCardBundle {
        for (i, id) in action.bundle_card_ids.iter().take(action.bundle_len as usize).enumerate() {
            b.candidate_token_named(slot, i + 1, "card_id", id.ok_or(ObsError::InvalidActionSlot)?.name())?;
        }
    } else { item_token(action, slot, b)?; }
    // relational_observation.py:763-794 removes the only reward routing scalars (0 and 1).
    Ok(())
}

/// Frozen relational_observation.py:118-217. Visible DAG only, no RNG calls.
fn analyze(map: &ActMap, i: usize, active: &mut [bool], memo: &mut [Option<[i32; 8]>]) -> Result<[i32; 8], ObsError> {
    if let Some(row) = memo[i] { return Ok(row); }
    if active[i] { return Err(ObsError::UnsupportedState("visible map cycle")); }
    active[i] = true;
    let point = &map.points[i];
    let children: Vec<_> = point.children.iter().map(|&child| analyze(map, child as usize, active, memo)).collect::<Result<_, _>>()?;
    let mut row = [0; 8];
    for (offset, kind) in [(0, "ELITE"), (2, "REST_SITE"), (4, "SHOP")] {
        let own = i32::from(point.point_type.name() == kind);
        row[offset] = own + children.iter().map(|c| c[offset]).min().unwrap_or(0);
        row[offset + 1] = own + children.iter().map(|c| c[offset + 1]).max().unwrap_or(0);
    }
    for (offset, kind) in [(6, "REST_SITE"), (7, "SHOP")] {
        row[offset] = if point.point_type.name() == kind { 1 } else {
            children.iter().map(|c| c[offset]).filter(|&v| v >= 0).min().map_or(-1, |v| v + 1)
        };
    }
    active[i] = false;
    memo[i] = Some(row);
    Ok(row)
}

fn map_candidate(run: &RunManager, action: &RunAction, slot: usize, b: &mut ObsBuffers<'_>) -> Result<(), ObsError> {
    let map = run.visible_map().ok_or(ObsError::UnsupportedState("map unavailable"))?;
    let coord = action.coord.ok_or(ObsError::InvalidActionSlot)?;
    let index = map.point_index(coord).ok_or(ObsError::InvalidActionSlot)? as usize;
    let row = analyze(map, index, &mut vec![false; map.points.len()], &mut vec![None; map.points.len()])?;
    b.candidate_token_named(slot, 0, "action_kind", "move")?;
    // The parent encoder owns token 1; relational code adds forced-prefix tokens 2 and 3.
    b.candidate_token_named(slot, 1, "map_point_type", map.points[index].point_type.name())?;
    let mut cursor = index;
    for token_slot in 2..=3 {
        if map.points[cursor].children.len() != 1 { break; }
        cursor = map.points[cursor].children[0] as usize;
        b.candidate_token_named(slot, token_slot, "map_point_type", map.points[cursor].point_type.name())?;
    }
    for (scalar, value) in row.into_iter().enumerate() {
        b.candidate_scalar(slot, scalar, value, if scalar < 6 { 8.0 } else { 20.0 }, true);
    }
    b.candidate_bool(slot, 0, true);
    Ok(())
}
