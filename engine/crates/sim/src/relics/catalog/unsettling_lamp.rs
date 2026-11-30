use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // UnsettlingLamp.BeforePowerAmountChanged selects the first eligible source
    // before ModifyPowerAmountGivenMultiplicative, including Artifact filtering.
    mask: Mask::add(&[Hook::BeforePowerAmountChanged]),
    event: |combat, r, owner, hook, ev| match hook {
        Hook::BeforeCombatStart | Hook::AfterCombatEnd => {
            // UnsettlingLamp.BeforeCombatStart/AfterCombatEnd reset its source
            // and first triggering power's ITemporaryPower internal exemption.
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].doubled_powers.get_or_insert_with(Vec::new).clear();
            combat.run.relics[r].card = None;
        },
        Hook::BeforePowerAmountChanged => {
            // UnsettlingLamp.BeforePowerAmountChanged: exact applier, opposite
            // side, explicit card source, visible Debuff, and no Artifact.
            if let Ev::PowerAmount { target, id, amount, applier, source: Some(k), instance: Some(p) } = ev
                && combat.run.relics[r].card.is_none()
                && !combat.run.relics[r].flag1
                && applier == Some(owner)
                && combat.cr(target).side != combat.cr(owner).side
                && power_meta(id).visible
                && Combat::power_type_for_amount(id, amount) == PowerType::Debuff
                && !combat.has_power(target, PowerId::Artifact)
            {
                combat.run.relics[r].card = Some(k);
                combat.run.relics[r].doubled_powers.get_or_insert_with(Vec::new).push(p);
            }
        },
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev && combat.run.relics[r].card == Some(k) {
                combat.run.relics[r].flag1 = true;
            }
        },
        _ => {},
    },
    power_given: |c, r, owner, id, amount, source| {
        if c.run.relics[r].flag1 || Combat::power_type_for_amount(id, amount) != PowerType::Debuff
        {
            return amount;
        }
        debug_assert_eq!(c.run.relics[r].owner, owner);
        // UnsettlingLamp.ModifyPowerAmountGivenMultiplicative: only the source
        // selected by BeforePowerAmountChanged; no active-card/owner heuristic.
        if source.is_none() || c.run.relics[r].card != source { return amount; }
        if c.run.relics[r].doubled_powers.as_ref().is_some_and(|powers|
            powers.iter().any(|&p| Combat::relic_temporary_internal_power(c.powers[p as usize].id) == Some(id))) {
            return amount;
        }
        amount * 2
    },
    ..DEFAULT
};
