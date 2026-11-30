//! Standard 0.113.0 event reducers. Resource mutations are executed by the
//! choosing owner's driver, in the returned order; no shared player fallback.
use super::{EventEffect, EventState, EventOptionIdentity, EventParameter};
use crate::{identity::{EventId, EventOptionId as O, EventPageId as P},
    run::event_vars as v, tables::{CardId, RelicId}};

pub(crate) enum Outcome {
    Continue,
    Effects(Vec<EventEffect>),
    WaterfallRelic,
    WaterfallRare,
    MuseumTake(RelicId),
    Wuppy(i32),
    Potion,
}

pub(crate) fn owns(id: EventId) -> bool {
    matches!(id, EventId::WaterfallOfObviousSecrets | EventId::WuppyInTrouble |
        EventId::MuseumOfTorture | EventId::ShrineOfTheWarlord | EventId::ThermaeNonupeipe)
}

pub(crate) fn has_event_pet(relics: &[crate::relic::Relic], deck: &[crate::card::Card]) -> bool {
    relics.iter().any(|r| matches!(r.id,
        RelicId::Byrdpip | RelicId::Byrdine | RelicId::Wuppy | RelicId::PaelsLegion))
        || deck.iter().any(|c| c.id == CardId::ByrdonisEgg)
}

pub(crate) fn is_allowed(id: EventId, act_index: i32, ancient: Option<EventId>,
    players: impl IntoIterator<Item = (i32, i32, i32, bool)>) -> bool {
    match id {
        EventId::MuseumOfTorture => act_index == 1,
        EventId::ShrineOfTheWarlord => ancient != Some(EventId::Tanx),
        EventId::ThermaeNonupeipe => ancient != Some(EventId::Nonupeipe)
            && players.into_iter().all(|(gold, hp, max_hp, _)| gold > 175 && i64::from(hp) * 4 <= i64::from(max_hp) * 3),
        EventId::WuppyInTrouble => players.into_iter().all(|(_, hp, _, pet)| hp > 0 && !pet),
        EventId::WaterfallOfObviousSecrets => true,
        _ => false,
    }
}

pub(crate) fn initialize(event: &mut EventState) -> Result<(), &'static str> {
    match event.id {
        EventId::WaterfallOfObviousSecrets => event.options.replace_ids([
            (O::WaterfallOfObviousSecretsInitialEnter, "ENTER", "")]),
        EventId::WuppyInTrouble => event.options.replace_ids([
            (O::WuppyInTroubleInitialHelpImmediately, "HELP_IMMEDIATELY", ""),
            (O::WuppyInTroubleInitialBeCautious, "BE_CAUTIOUS", ""),
            (O::WuppyInTroubleInitialIgnore, "IGNORE", "")]),
        EventId::MuseumOfTorture => {
            let pool = [RelicId::ObsidianVice, RelicId::Thumbscrew, RelicId::TormentousCollar];
            event.relics.push(pool[event.rng.choice_index(pool.len())]);
            event.options.replace_ids([(O::MuseumOfTortureInitialContinue, "CONTINUE", "")]);
        }
        EventId::ShrineOfTheWarlord => event.options.replace_ids([
            (O::ShrineOfTheWarlordInitialTakeWeapon, "TAKE_WEAPON", ""),
            (O::ShrineOfTheWarlordInitialTakeShield, "TAKE_SHIELD", ""),
            (O::ShrineOfTheWarlordInitialTakeWings, "TAKE_WINGS", "")]),
        EventId::ThermaeNonupeipe => {
            // Nonupeipe.AllPossibleOptions retains BeautifulBracelet last;
            // CalculateVars excludes only LoomingFruit, not owner eligibility.
            let pool = [
                RelicId::BlessedAntler, RelicId::BrilliantScarf, RelicId::DelicateFrond,
                RelicId::DiamondDiadem, RelicId::FurCoat, RelicId::Glitter,
                RelicId::JewelryBox, RelicId::SignetRing, RelicId::BeautifulBracelet,
            ];
            event.relics.push(pool[event.rng.choice_index(pool.len())]);
            event.options.replace_ids([
                (O::ThermaeNonupeipeInitialThermalBaths, "THERMAL_BATHS", ""),
                (O::ThermaeNonupeipeInitialPrivateOasis, "PRIVATE_OASIS", ""),
                (O::ThermaeNonupeipeInitialDrinkWaters, "DRINK_WATERS", "")]);
        }
        _ => return Err("not a 0.113 event"),
    }
    Ok(())
}

/// Decimal 5% is truncated by Creature.LoseHpInternal, not rounded as a tooltip.
pub(crate) fn wuppy_hp_loss(hp: i32) -> i32 { hp.max(0) / 20 }

pub(crate) fn choose(event: &mut EventState, option: EventOptionIdentity, gold: i32)
    -> Result<Outcome, &'static str>
{
    if !event.options.iter().any(|o| o.option_id == option && o.enabled) {
        return Err("invalid 0.113 event option");
    }
    let outcome = match option.id {
        O::WaterfallOfObviousSecretsInitialEnter => {
            event.options.set_page(P::WaterfallOfObviousSecretsEnter, EventParameter::None);
            event.options.replace_ids([
                (O::WaterfallOfObviousSecretsEnterBeNice, "BE_NICE", ""),
                (O::WaterfallOfObviousSecretsEnterBeatUp, "BEAT_UP", ""),
                (O::WaterfallOfObviousSecretsEnterNegotiate, "NEGOTIATE", "")]);
            event.options[2].enabled = gold >= v::waterfall_of_obvious_secrets::NEGOTIATE_COST;
            return Ok(Outcome::Continue);
        }
        O::WaterfallOfObviousSecretsEnterBeNice =>
            Outcome::Effects(vec![EventEffect::AddCard(CardId::DingyDagger)]),
        O::WaterfallOfObviousSecretsEnterBeatUp => Outcome::WaterfallRelic,
        O::WaterfallOfObviousSecretsEnterNegotiate => Outcome::WaterfallRare,
        O::MuseumOfTortureInitialContinue => {
            event.options.set_page(P::MuseumOfTortureLocked, EventParameter::None);
            event.options.replace_ids([(O::MuseumOfTortureLockedContinue, "CONTINUE", "")]);
            return Ok(Outcome::Continue);
        }
        O::MuseumOfTortureLockedContinue => {
            event.options.set_page(P::MuseumOfTortureDisplay, EventParameter::None);
            event.options.replace_ids([
                (O::MuseumOfTortureDisplayTake, "TAKE", ""),
                (O::MuseumOfTortureDisplayBreakOut, "BREAK_OUT", "")]);
            return Ok(Outcome::Continue);
        }
        O::MuseumOfTortureDisplayTake => Outcome::MuseumTake(
            *event.relics.first().ok_or("Museum retained relic missing")?),
        O::MuseumOfTortureDisplayBreakOut =>
            Outcome::Effects(vec![EventEffect::LoseMaxHp(v::museum_of_torture::MAX_HP)]),
        O::ShrineOfTheWarlordInitialTakeWeapon =>
            Outcome::Effects(vec![EventEffect::AddCard(CardId::MightyWeapon)]),
        O::ShrineOfTheWarlordInitialTakeShield =>
            Outcome::Effects(vec![EventEffect::AddCard(CardId::MightyShield)]),
        O::ShrineOfTheWarlordInitialTakeWings => Outcome::Effects(vec![
            EventEffect::AddCard(CardId::Clumsy), EventEffect::AddRelic(RelicId::MightyWings)]),
        O::ThermaeNonupeipeInitialThermalBaths => Outcome::Effects(vec![
            EventEffect::LoseGold(v::thermae_nonupeipe::THERMAL_BATHS_COST), EventEffect::AddRelic(RelicId::BathTowel)]),
        O::ThermaeNonupeipeInitialPrivateOasis => Outcome::Effects(vec![
            EventEffect::LoseGold(gold), EventEffect::AddRelic(RelicId::BathRobes)]),
        O::ThermaeNonupeipeInitialDrinkWaters => {
            let mut effects = vec![EventEffect::LoseHp(v::thermae_nonupeipe::DRINK_HP_LOSS)];
            effects.extend((0..v::thermae_nonupeipe::DRINK_GUILTY_COUNT).map(|_| EventEffect::AddCard(CardId::Guilty)));
            effects.push(EventEffect::AddRelic(*event.relics.first().ok_or("Thermae retained relic missing")?));
            Outcome::Effects(effects)
        }
        O::WuppyInTroubleInitialHelpImmediately => Outcome::Wuppy(v::wuppy_in_trouble::IMMEDIATE_WUPPY_HP),
        O::WuppyInTroubleInitialBeCautious => Outcome::Wuppy(v::wuppy_in_trouble::CAUTIOUS_WUPPY_HP),
        O::WuppyInTroubleInitialIgnore => Outcome::Potion,
        _ => return Err("invalid 0.113 event option"),
    };
    Ok(outcome)
}

/// CurseCardPool filtered to modifier-generated cards, sorted by ModelId.
pub(crate) fn museum_curse(pool: impl IntoIterator<Item = CardId>, rng: &mut crate::rng::Rng)
    -> Result<CardId, &'static str>
{
    let mut pool: Vec<_> = pool.into_iter()
        .filter(|id| crate::tables::card_info(*id, false).is_some_and(|c| c.gen_modifiers))
        .collect();
    pool.sort_by_key(|id| id.name());
    if pool.is_empty() { return Err("Museum modifier curse pool empty"); }
    Ok(pool[rng.choice_index(pool.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    #[test]
    fn waterfall_menu_locks_negotiate_without_advancing_event_rng() {
        let mut event = EventState::new(EventId::WaterfallOfObviousSecrets, Rng::new(3));
        initialize(&mut event).unwrap();
        let before = event.rng.counter;
        let enter = event.options[0].option_id;
        assert!(matches!(choose(&mut event, enter, 69).unwrap(), Outcome::Continue));
        assert!(!event.options[2].enabled);
        let locked = event.options[2].option_id;
        assert!(choose(&mut event, locked, 69).is_err());
        assert_eq!(event.rng.counter, before);
    }
}
