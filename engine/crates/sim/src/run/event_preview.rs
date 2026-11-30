//! Public option consequences from Models/Events/*.cs in capture A6CC282C (0.113.0).
//! No option is evaluated by executing its callback, selecting a reward or reading RNG.
use crate::{card::Card, identity::{EnchantmentId, EventOptionId}, tables::*};
use super::{EventDescription as D, EventOptionIdentity, EventParameter, EventDish, event_vars as v};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicEventTiming { Immediate, OnSelection, AfterVictory, FutureCombat, Confirmation }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicEventSubject {
    Card(CardId), Relic(RelicId), Potion(PotionId), Enchantment(EnchantmentId), CardType(CardType),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PublicEventParameter {
    pub variable: &'static str,
    pub amount: i32,
    pub fraction: [f32; 2],
    pub timing: PublicEventTiming,
    pub subject: Option<PublicEventSubject>,
}
impl PublicEventParameter {
    pub const fn integer(variable: &'static str, amount: i32) -> Self {
        Self { variable, amount, fraction: [0.; 2], timing: PublicEventTiming::Immediate, subject: None }
    }
    pub fn decimal(variable: &'static str, value: f64) -> Result<Self, &'static str> {
        let whole = value.trunc();
        let fraction = (value - whole) as f32;
        let tail = (value - whole - f64::from(fraction)) as f32;
        if !value.is_finite() || whole < i32::MIN as f64 || whole > i32::MAX as f64
            || whole + f64::from(fraction) + f64::from(tail) != value {
            return Err("public event amount needs exact numeric representation");
        }
        Ok(Self { amount: whole as i32, fraction: [fraction, tail], ..Self::integer(variable, 0) })
    }
    pub const fn at(mut self, timing: PublicEventTiming) -> Self { self.timing = timing; self }
    pub const fn subject(mut self, subject: PublicEventSubject) -> Self { self.subject = Some(subject); self }
}

/// Only values already displayed by the current event, never the event's raw scratch/RNG.
#[derive(Clone, Copy, Debug)]
pub enum PublicEventDynamic { None, Price(i32), Damage(i32), Stage(i32), CardType(CardType), Relic(RelicId) }
#[derive(Clone, Copy)]
pub struct PublicEventContext<'a> {
    pub hp: i32,
    pub max_hp: i32,
    pub gold: i32,
    pub deck: &'a [Card],
    pub players: usize,
    pub description: Option<D>,
    pub dynamic: PublicEventDynamic,
}

pub(crate) fn event_dynamic(event: Option<&super::events::EventState>) -> Result<PublicEventDynamic, &'static str> {
    use crate::identity::EventId as E;
    let Some(event) = event else { return Ok(PublicEventDynamic::None); };
    Ok(match event.id {
        E::AbyssalBaths => PublicEventDynamic::Damage(event.ints[0]),
        E::CrystalSphere | E::LuminousChoir | E::WhisperingHollow => PublicEventDynamic::Price(event.ints[0]),
        E::TabletOfTruth => PublicEventDynamic::Stage(event.ints[0]),
        E::WarHistorianRepy => PublicEventDynamic::Stage(i32::from(event.options.page.id != event.id.initial_page())),
        E::TinkerTime => PublicEventDynamic::CardType(match event.ints[1] {
            0 => CardType::Attack, 1 => CardType::Skill, 2 => CardType::Power,
            _ => return Err("invalid displayed TinkerTime type"),
        }),
        // ThermaeNonupeipe.cs:73,86 names the Drink relic from the initial page on;
        // MuseumOfTorture.cs:85-87 reveals its offered relic only on the DISPLAY page.
        E::ThermaeNonupeipe => PublicEventDynamic::Relic(*event.relics.first().ok_or("Thermae retained relic missing")?),
        E::MuseumOfTorture if event.options.page.id == crate::identity::EventPageId::MuseumOfTortureDisplay =>
            PublicEventDynamic::Relic(*event.relics.first().ok_or("Museum retained relic missing")?),
        _ => PublicEventDynamic::None,
    })
}

/// Exhaustive over the original option registry, including locked/continuation rows.
/// Quantities are the displayed offer, not a prediction of a hidden random selection.
pub fn public_event_parameters(option: EventOptionIdentity, ctx: PublicEventContext<'_>)
    -> Result<Vec<PublicEventParameter>, &'static str> {
    use EventOptionId::*;
    use PublicEventTiming::*;
    use PublicEventSubject as S;
    let mut out = Vec::new();
    macro_rules! p {
        ($name:literal, $n:expr) => {{ out.push(PublicEventParameter::integer($name, $n)); }};
        ($name:literal, $n:expr, $timing:expr) => {{ out.push(PublicEventParameter::integer($name, $n).at($timing)); }};
    }
    macro_rules! subject {
        ($name:literal, $n:expr, $subject:expr) => {{
            out.push(PublicEventParameter::integer($name, $n).subject($subject));
        }};
    }
    macro_rules! enchant {
        ($n:expr, $amount:expr, $id:ident) => {
            subject!("CardsEnchant", $n, S::Enchantment(EnchantmentId::$id));
            subject!("EnchantmentAmount", $amount, S::Enchantment(EnchantmentId::$id));
        };
    }
    let price = || match ctx.dynamic { PublicEventDynamic::Price(n) => Ok(n), _ => Err("displayed event price missing") };
    let displayed = || -> Result<i32, &'static str> {
        Ok(match ctx.description {
            Some(D::DenseVegetationTrudgeGold(n) | D::DenseVegetationRestHeal(n)
                | D::ColossalFlowerExtractGold(n) | D::ColossalFlowerReachDeeperDamage(n)
                | D::ColossalFlowerPollinousCoreDamage(n) | D::SunkenTreasurySmallGold(n)
                | D::SunkenTreasuryLargeGold(n) | D::SunkenStatueDive(n)
                | D::LostWispSearchGold(n) | D::UnrestSiteHeal(n) | D::SpiralingWhirlpoolHeal(n)
                | D::ThisOrThatPlainGold(n) | D::TabletDecipherCost(n)
                | D::BridgeHoldOn(n) | D::FakeMerchantCost(n)) => n,
            _ => return Err("displayed dynamic event amount missing"),
        })
    };
    match option.id {
        AbyssalBathsInitialImmerse | AbyssalBathsAllLinger => {
            let PublicEventDynamic::Damage(n) = ctx.dynamic else { return Err("displayed bath damage missing"); };
            p!("HpCost", n); p!("MaxHpGain", v::abyssal_baths::MAX_HP);
        }
        AbyssalBathsInitialAbstain => p!("Heal", v::abyssal_baths::HEAL),
        AbyssalBathsAllExitBaths | EndlessConveyorGrabSomethingOffTheBeltLeave |
        RelicTraderProceed | TabletOfTruthDecipherGiveUp | SelfHelpBookInitialNoOptions |
        FakeMerchantNFakeMerchantOnProceedButtonReleased | MockEventModelInitialTest |
        TheArchitectDialogueCurrentLineIndex => p!("Continue", 1),
        AmalgamatorInitialCombineStrikes => { p!("CardsRemove", 2); subject!("CardsGain", 1, S::Card(CardId::UltimateStrike)); }
        AmalgamatorInitialCombineDefends => { p!("CardsRemove", 2); subject!("CardsGain", 1, S::Card(CardId::UltimateDefend)); }
        AromaOfChaosInitialLetGo | EndlessConveyorInitialObserveChef => {
            if option.id == AromaOfChaosInitialLetGo { p!("CardsTransform", 1); } else { p!("CardsUpgrade", 1); }
        }
        // DoorsOfLightAndDark.cs:23 selects one upgradeable card in 0.113.0.
        AromaOfChaosInitialMaintainControl | DoorsOfLightAndDarkInitialLight => p!("CardsUpgrade", 1),
        BattlewornDummyInitialSetting1 | BattlewornDummyInitialSetting2 | BattlewornDummyInitialSetting3 => {
            p!("Combat", 1); p!("VictoryTurnLimit", 3);
            match option.id {
                BattlewornDummyInitialSetting1 => p!("PotionsGain", 1, AfterVictory),
                BattlewornDummyInitialSetting2 => p!("CardsUpgrade", 2, AfterVictory),
                _ => p!("RelicsGain", 1, AfterVictory),
            }
        }
        BrainLeechInitialRip => {
            p!("HpCost", v::brain_leech::RIP_HP_LOSS); p!("CardsGain", v::brain_leech::REWARD_COUNT, OnSelection);
            p!("CardChoices", v::brain_leech::RIP_CARD_CHOICES as i32);
        }
        BrainLeechInitialShareKnowledge => { p!("CardsGain", 1, OnSelection); p!("CardChoices", v::brain_leech::FROM_CARD_CHOICE_COUNT as i32); }
        BugslayerInitialExtermination => subject!("CardsGain", 1, S::Card(CardId::Exterminate)),
        BugslayerInitialSquash => subject!("CardsGain", 1, S::Card(CardId::Squash)),
        ByrdonisNestInitialEat => p!("MaxHpGain", v::byrdonis_nest::MAX_HP),
        ByrdonisNestInitialTake => subject!("CardsGain", 1, S::Card(CardId::ByrdonisEgg)),
        ColorfulPhilosophersInitialCardPoolEnergyColorNameToUpperInvariant => {
            p!("CardsGain", 3, OnSelection); p!("CardChoices", v::colorful_philosophers::CARDS as i32);
        }
        ColossalFlowerInitialExtractCurrentPrizeNumberOfDigs1 |
        ColossalFlowerReachDeeperNumberOfDigsExtractCurrentPrizeNumberOfDigs1 |
        ColossalFlowerReachDeeper2ExtractInstead => p!("GoldGain", displayed()?),
        ColossalFlowerInitialReachDeeperNumberOfDigs1 |
        ColossalFlowerReachDeeperNumberOfDigsReachDeeperNumberOfDigs1 => {
            p!("HpCost", displayed()?); p!("Continue", 1);
        }
        ColossalFlowerReachDeeper2PollinousCore => {
            p!("HpCost", displayed()?); subject!("RelicsGain", 1, S::Relic(RelicId::PollinousCore));
        }
        CrystalSphereInitialUncoverFuture => {
            p!("GoldCost", price()?); p!("DivinationsGain", v::crystal_sphere::UNCOVER_FUTURE_PROPHESIZE_COUNT);
        }
        CrystalSphereInitialPaymentPlan => {
            subject!("CursesGain", 1, S::Card(CardId::Debt)); p!("DivinationsGain", v::crystal_sphere::PAYMENT_PLAN_COUNT);
        }
        CrystalSphereCrystalSphereMinigameCellClicked => p!("DivinationsCost", 1),
        DarvPageNameRelicIdEntry | HungryForMushroomsPageNameRelicIdEntry |
        NeowPageNameRelicIdEntry | NonupeipePageNameRelicIdEntry | OrobasPageNameRelicIdEntry |
        PaelPageNameRelicIdEntry | TanxPageNameRelicIdEntry | TezcataraPageNameRelicIdEntry |
        VakuuPageNameRelicIdEntry | DollRoomTakeTake => p!("RelicsGain", 1),
        OrobasInitialOptionPool3Locked | GraveOfTheForgottenInitialConfrontLocked |
        SelfHelpBookInitialReadTheBackLocked | SelfHelpBookInitialReadPassageLocked |
        SelfHelpBookInitialReadEntireBookLocked | StoneOfAllTimeInitialLiftLocked |
        StoneOfAllTimeInitialPushLocked | SymbioteInitialApproachLocked |
        WoodCarvingsInitialSnakeLocked | ZenWeaverInitialLocked |
        RanwidTheElderInitialPotionLocked | RanwidTheElderInitialRelicLocked => p!("Locked", 1),
        DenseVegetationInitialTrudgeOn => { p!("HpCost", v::dense_vegetation::HP_LOSS); p!("GoldGain", displayed()?); }
        DenseVegetationInitialRest => { p!("Heal", displayed()?); p!("Combat", 1, OnSelection); }
        DenseVegetationRestFight => p!("Combat", 1),
        DollRoomInitialRandom => p!("RelicsGain", 1),
        DollRoomInitialTakeSomeTime => {
            p!("HpCost", v::doll_room::TAKE_TIME_HP_LOSS); p!("RelicsGain", 1, OnSelection); p!("RelicChoices", 2);
        }
        DollRoomInitialExamine => { p!("HpCost", v::doll_room::EXAMINE_HP_LOSS); p!("RelicsGain", 1, OnSelection); p!("RelicChoices", 3); }
        DoorsOfLightAndDarkInitialDark => p!("CardsRemove", 1),
        DrowningBeaconInitialBottle => subject!("PotionsGain", 1, S::Potion(PotionId::Glowwaterpotion)),
        DrowningBeaconInitialClimb => {
            p!("MaxHpCost", v::drowning_beacon::HP_LOSS); subject!("RelicsGain", 1, S::Relic(RelicId::FresnelLens));
        }
        EndlessConveyorAllLocked => p!("GoldCost", v::endless_conveyor::GOLD),
        EndlessConveyorAllId => {
            let EventParameter::ConveyorDish(dish) = option.parameter else { return Err("displayed conveyor dish missing"); };
            if dish != EventDish::Fysh { p!("GoldCost", v::endless_conveyor::GOLD); }
            match dish {
                EventDish::Caviar => p!("MaxHpGain", v::endless_conveyor::CAVIAR_MAX_HP),
                EventDish::Spicy => p!("CardsUpgrade", 1),
                EventDish::Jelly => p!("CardsTransform", 1),
                EventDish::Eel => p!("CardsGain", 1),
                EventDish::Condiment => p!("PotionsGain", 1),
                EventDish::Clam => p!("Heal", v::endless_conveyor::CLAM_ROLL_HEAL),
                EventDish::Fysh => p!("GoldGain", v::endless_conveyor::GOLDEN_FYSH_GOLD),
                EventDish::Salad => subject!("CardsGain", 1, S::Card(CardId::FeedingFrenzyCard)),
            }
        }
        FakeMerchantNFakeMerchantMerchantRelicEntry => { p!("GoldCost", displayed()?); p!("RelicsGain", 1); }
        FieldOfManSizedHolesInitialResist => {
            p!("CardsRemove", v::field_of_man_sized_holes::CARDS as i32); subject!("CursesGain", 1, S::Card(CardId::Normality));
        }
        FieldOfManSizedHolesInitialEnterYourHole => { enchant!(1, 1, PerfectFit); }
        GraveOfTheForgottenInitialConfront => { subject!("CursesGain", 1, S::Card(CardId::Decay)); enchant!(1, 1, SoulsPower); }
        GraveOfTheForgottenInitialAccept => subject!("RelicsGain", 1, S::Relic(RelicId::ForgottenSoul)),
        InfestedAutomatonInitialStudy => subject!("CardsGain", 1, S::CardType(CardType::Power)),
        InfestedAutomatonInitialTouchCore => { p!("CardsGain", 1); p!("CardEnergyCost", 0); }
        JungleMazeAdventureInitialSoloQuest | JungleMazeAdventureInitialJoinForces => {
            let Some(D::JungleSoloGold(bits) | D::JungleJoinGold(bits)) = ctx.description else { return Err("displayed jungle gold missing"); };
            out.push(PublicEventParameter::decimal("GoldGain", f64::from_bits(bits))?);
            if option.id == JungleMazeAdventureInitialSoloQuest { p!("HpCost", v::jungle_maze_adventure::SOLO_HP); }
        }
        LostWispInitialClaim => { subject!("CursesGain", 1, S::Card(CardId::Decay)); subject!("RelicsGain", 1, S::Relic(RelicId::LostWisp)); }
        LostWispInitialSearch => p!("GoldGain", displayed()?),
        LuminousChoirInitialReachIntoTheFlesh => { p!("CardsRemove", 2); subject!("CursesGain", 1, S::Card(CardId::SporeMind)); }
        LuminousChoirInitialOfferTribute => { p!("GoldCost", price()?); p!("RelicsGain", 1); }
        LuminousChoirInitialOfferTributeLocked => p!("GoldCost", price()?),
        MorphicGroveInitialLoner => p!("MaxHpGain", v::morphic_grove::MAX_HP),
        MorphicGroveInitialGroup => { p!("GoldCost", ctx.gold); p!("CardsTransform", 2); }
        PotionCourierInitialGrabPotions => subject!("PotionsGain", v::potion_courier::FOUL_POTIONS as i32, S::Potion(PotionId::Foulpotion)),
        PotionCourierInitialRansack => p!("PotionsGain", 1),
        PunchOffInitialNab => { subject!("CursesGain", 1, S::Card(CardId::Injury)); p!("RelicsGain", 1); }
        PunchOffInitialICanTakeThem | PunchOffICanTakeThemFight => {
            p!("Combat", 1); p!("RelicsGain", 1, AfterVictory); p!("PotionsGain", 1, AfterVictory);
        }
        RanwidTheElderInitialGold => { p!("GoldCost", v::ranwid_the_elder::GOLD); p!("RelicsGain", 1); }
        RanwidTheElderInitialPotion => { p!("PotionsCost", 1); p!("RelicsGain", 1); }
        RanwidTheElderInitialRelic => { p!("RelicsCost", 1); p!("RelicsGain", 2); }
        ReflectionsInitialTouchAMirror => { p!("CardsDowngrade", 2); p!("CardsUpgrade", 4); }
        ReflectionsInitialShatter => { p!("CardsDuplicate", ctx.deck.len() as i32); subject!("CursesGain", 1, S::Card(CardId::BadLuck)); }
        RelicTraderInitialTop | RelicTraderInitialMiddle | RelicTraderInitialBottom => { p!("RelicsCost", 1); p!("RelicsGain", 1); }
        RoomFullOfCheeseInitialGorge => { p!("CardsGain", 2, OnSelection); p!("CardChoices", 8); }
        RoomFullOfCheeseInitialSearch => {
            p!("HpCost", v::room_full_of_cheese::DAMAGE); subject!("RelicsGain", 1, S::Relic(RelicId::ChosenCheese));
        }
        RoundTeaPartyInitialEnjoyTea => { p!("Heal", ctx.max_hp - ctx.hp); subject!("RelicsGain", 1, S::Relic(RelicId::RoyalPoison)); }
        RoundTeaPartyInitialPickFight => { p!("HpCost", v::round_tea_party::DAMAGE, OnSelection); p!("RelicsGain", 1, OnSelection); }
        RoundTeaPartyPickFightContinueFight => { p!("HpCost", v::round_tea_party::DAMAGE); p!("RelicsGain", 1); }
        SapphireSeedInitialEat => { p!("Heal", v::sapphire_seed::HEAL); p!("CardsUpgrade", 1); }
        SapphireSeedInitialPlant => { enchant!(1, 1, Sown); }
        SelfHelpBookInitialReadTheBack => { enchant!(1, v::self_help_book::ENCHANTMENT_AMOUNT, Sharp); }
        SelfHelpBookInitialReadPassage => { enchant!(1, v::self_help_book::ENCHANTMENT_AMOUNT, Nimble); }
        SelfHelpBookInitialReadEntireBook => { enchant!(1, v::self_help_book::ENCHANTMENT_AMOUNT, Swift); }
        SlipperyBridgeInitialOvercome => p!("CardsRemove", 1),
        SlipperyBridgeInitialHoldOn0 | SlipperyBridgeHoldOnHoldOnSuffixHoldOnHoldOnSuffix2 => {
            p!("HpCost", displayed()?); p!("Continue", 1);
        }
        SpiralingWhirlpoolInitialDrink => p!("Heal", displayed()?),
        SpiralingWhirlpoolInitialObserve => { enchant!(1, 1, Spiral); }
        SpiritGrafterInitialLetItIn => {
            p!("Heal", v::spirit_grafter::LET_IT_IN_HEAL_AMOUNT); subject!("CardsGain", 1, S::Card(CardId::Metamorphosis));
        }
        SpiritGrafterInitialRejection => { p!("HpCost", v::spirit_grafter::REJECTION_HP_LOSS); p!("CardsUpgrade", 1); }
        StoneOfAllTimeInitialLift => { p!("PotionsCost", 1); p!("MaxHpGain", v::stone_of_all_time::DRINK_MAX_HP_GAIN); }
        StoneOfAllTimeInitialPush => {
            p!("HpCost", v::stone_of_all_time::PUSH_HP_LOSS); enchant!(1, v::stone_of_all_time::PUSH_VIGOROUS_AMOUNT, Vigorous);
        }
        SunkenStatueInitialGrabSword => subject!("RelicsGain", 1, S::Relic(RelicId::SwordOfStone)),
        SunkenStatueInitialDiveIntoWater => { p!("HpCost", v::sunken_statue::HP_LOSS); p!("GoldGain", displayed()?); }
        SunkenTreasuryInitialFirstChest => p!("GoldGain", displayed()?),
        SunkenTreasuryInitialSecondChest => { p!("GoldGain", displayed()?); subject!("CursesGain", 1, S::Card(CardId::Greed)); }
        SymbioteInitialApproach => { enchant!(1, 1, Corrupted); }
        SymbioteInitialKillWithFire => p!("CardsTransform", v::symbiote::CARDS as i32),
        TabletOfTruthInitialSmash => p!("Heal", v::tablet_of_truth::SMASH_HP_GAIN),
        TabletOfTruthInitialDecipher1 | TabletOfTruthDecipherDecipherCountDecipher => {
            p!("MaxHpCost", displayed()?);
            let PublicEventDynamic::Stage(stage) = ctx.dynamic else { return Err("displayed decipher stage missing"); };
            p!("CardsUpgrade", if stage == 4 { ctx.deck.iter().filter(|c| !c.upgraded
                && card_info(c.id, false).is_some_and(|i| i.upgradable)).count() as i32 } else { 1 });
        }
        TeaMasterInitialBoneTea | TeaMasterInitialBoneTeaLocked => {
            p!("GoldCost", v::tea_master::BONE_TEA_COST);
            if option.id == TeaMasterInitialBoneTea { subject!("RelicsGain", 1, S::Relic(RelicId::BoneTea)); }
        }
        TeaMasterInitialEmberTea | TeaMasterInitialEmberTeaLocked => {
            p!("GoldCost", v::tea_master::EMBER_TEA_COST);
            if option.id == TeaMasterInitialEmberTea { subject!("RelicsGain", 1, S::Relic(RelicId::EmberTea)); }
        }
        TeaMasterInitialTeaOfDiscourtesy => subject!("RelicsGain", 1, S::Relic(RelicId::TeaOfDiscourtesy)),
        TheArchitectProceed => p!("WinRun", 1),
        TheFutureOfPotionsInitialPotion => { p!("PotionsCost", 1); p!("CardsGain", 1, OnSelection); p!("CardChoices", 3); p!("CardsUpgrade", 1, OnSelection); }
        TheLanternKeyInitialReturnTheKey | TheLanternKeyDoneReturnTheKey => p!("GoldGain", v::the_lantern_key::GOLD),
        TheLanternKeyInitialKeepTheKey | TheLanternKeyKeepTheKeyFight => {
            p!("Combat", 1); out.push(PublicEventParameter::integer("CardsGain", 1).subject(S::Card(CardId::LanternKey)).at(AfterVictory));
        }
        TheLegendsWereTrueInitialNabTheMap => subject!("CardsGain", 1, S::Card(CardId::SpoilsMap)),
        TheLegendsWereTrueInitialSlowlyFindAnExit => { p!("HpCost", v::the_legends_were_true::DAMAGE); p!("PotionsGain", 1); }
        ThisOrThatInitialPlain => { p!("HpCost", v::this_or_that::HP_LOSS); p!("GoldGain", displayed()?); }
        ThisOrThatInitialOrnate => { p!("RelicsGain", 1); subject!("CursesGain", 1, S::Card(CardId::Clumsy)); }
        TinkerTimeInitialChooseCardType => p!("Continue", 1),
        TinkerTimeChooseCardTypeAttack => {
            subject!("CardType", 1, S::CardType(CardType::Attack)); p!("Damage", v::tinker_time::DAMAGE, OnSelection);
        }
        TinkerTimeChooseCardTypeSkill => {
            subject!("CardType", 1, S::CardType(CardType::Skill)); p!("Block", v::tinker_time::BLOCK, OnSelection);
        }
        TinkerTimeChooseCardTypePower => { subject!("CardType", 1, S::CardType(CardType::Power)); p!("Continue", 1); }
        TinkerTimeChooseRiderChaos | TinkerTimeChooseRiderChoking | TinkerTimeChooseRiderCurious |
        TinkerTimeChooseRiderEnergized | TinkerTimeChooseRiderExpertise | TinkerTimeChooseRiderImprovement |
        TinkerTimeChooseRiderSapping | TinkerTimeChooseRiderViolence | TinkerTimeChooseRiderWisdom => {
            subject!("CardsGain", 1, S::Card(CardId::MadScience)); p!("CardEnergyCost", 1);
            let PublicEventDynamic::CardType(kind) = ctx.dynamic else { return Err("displayed TinkerTime card type missing"); };
            use v::tinker_time as t;
            match kind { CardType::Attack => p!("Damage", t::DAMAGE), CardType::Skill => p!("Block", t::BLOCK), _ => {} }
            match option.id {
                TinkerTimeChooseRiderSapping => { p!("WeakPower", t::SAPPING_WEAK); p!("VulnerablePower", t::SAPPING_VULNERABLE); }
                TinkerTimeChooseRiderViolence => p!("Repeat", t::VIOLENCE_HITS),
                TinkerTimeChooseRiderChoking => p!("StranglePower", t::CHOKING_DAMAGE),
                TinkerTimeChooseRiderEnergized => p!("Energy", t::ENERGIZED_ENERGY),
                TinkerTimeChooseRiderWisdom => p!("Cards", t::WISDOM_CARDS),
                TinkerTimeChooseRiderExpertise => { p!("StrengthPower", t::EXPERTISE_STRENGTH); p!("DexterityPower", t::EXPERTISE_DEXTERITY); }
                TinkerTimeChooseRiderCurious => p!("CuriousReduction", t::CURIOUS_REDUCTION),
                TinkerTimeChooseRiderChaos => { p!("CardsGenerate", 1, FutureCombat); p!("GeneratedCardEnergyCost", 0, FutureCombat); }
                TinkerTimeChooseRiderImprovement => p!("ImprovementPower", 1, FutureCombat),
                _ => unreachable!("rider match is exhaustive above"),
            }
        }
        TrashHeapInitialDiveIn => { p!("HpCost", v::trash_heap::HP_LOSS); p!("RelicsGain", 1); }
        TrashHeapInitialGrab => { p!("GoldGain", v::trash_heap::GOLD); p!("CardsGain", 1); }
        TrialInitialAccept | TrialInitialReject | TrialRejectAccept => p!("Continue", 1),
        TrialRejectDoubleDown => p!("AbandonRun", 1, Confirmation),
        TrialMerchantGuilty => { subject!("CursesGain", 1, S::Card(CardId::Regret)); p!("RelicsGain", 2); }
        TrialMerchantInnocent => { subject!("CursesGain", 1, S::Card(CardId::Shame)); p!("CardsUpgrade", 2); }
        TrialNobleGuilty => p!("Heal", 10),
        TrialNobleInnocent => { subject!("CursesGain", 1, S::Card(CardId::Regret)); p!("GoldGain", 300); }
        TrialNondescriptGuilty => { subject!("CursesGain", 1, S::Card(CardId::Doubt)); p!("CardsGain", 2, OnSelection); p!("CardChoices", 3); }
        TrialNondescriptInnocent => { subject!("CursesGain", 1, S::Card(CardId::Doubt)); p!("CardsTransform", 2); }
        UnrestSiteInitialRest => { p!("Heal", displayed()?); subject!("CursesGain", 1, S::Card(CardId::PoorSleep)); }
        UnrestSiteInitialKill => { p!("MaxHpCost", v::unrest_site::MAX_HP_LOSS); p!("RelicsGain", 1); }
        WarHistorianRepyInitialUnlockCage | WarHistorianRepyInitialUnlockChest => {
            let keys = ctx.deck.iter().filter(|c| c.id == CardId::LanternKey).count() as i32;
            let n = if ctx.players == 1 && matches!(ctx.dynamic, PublicEventDynamic::Stage(0)) { keys.min(1) } else { keys };
            subject!("CardsRemove", n, S::Card(CardId::LanternKey));
            if option.id == WarHistorianRepyInitialUnlockCage { subject!("RelicsGain", 1, S::Relic(RelicId::HistoryCourse)); }
            else { p!("RelicsGain", 2); p!("PotionsGain", 2); }
        }
        WaterloggedScriptoriumInitialBloodyInk => p!("MaxHpGain", v::waterlogged_scriptorium::MAX_HP),
        WaterloggedScriptoriumInitialTentacleQuill | WaterloggedScriptoriumInitialTentacleQuillLocked => {
            p!("GoldCost", v::waterlogged_scriptorium::GOLD);
            if option.id == WaterloggedScriptoriumInitialTentacleQuill { enchant!(1, 1, Steady); }
        }
        WaterloggedScriptoriumInitialPricklySponge | WaterloggedScriptoriumInitialPricklySpongeLocked => {
            p!("GoldCost", v::waterlogged_scriptorium::PRICKLY_SPONGE_GOLD);
            if option.id == WaterloggedScriptoriumInitialPricklySponge { enchant!(v::waterlogged_scriptorium::CARDS as i32, 1, Steady); }
        }
        WelcomeToWongosInitialBargainBin | WelcomeToWongosInitialBargainBinLocked => {
            p!("GoldCost", v::welcome_to_wongos::BARGAIN_BIN_COST);
            if option.id == WelcomeToWongosInitialBargainBin { p!("RelicsGain", 1); }
        }
        WelcomeToWongosInitialFeaturedItem | WelcomeToWongosInitialFeaturedItemLocked => {
            p!("GoldCost", v::welcome_to_wongos::FEATURED_ITEM_COST);
            if option.id == WelcomeToWongosInitialFeaturedItem { p!("RelicsGain", 1); }
        }
        WelcomeToWongosInitialMysteryBox | WelcomeToWongosInitialMysteryBoxLocked => {
            p!("GoldCost", v::welcome_to_wongos::MYSTERY_BOX_COST);
            if option.id == WelcomeToWongosInitialMysteryBox {
                p!("RelicsGain", v::welcome_to_wongos::MYSTERY_BOX_RELIC_COUNT, FutureCombat);
                p!("Combats", v::welcome_to_wongos::MYSTERY_BOX_COMBAT_COUNT);
            }
        }
        WelcomeToWongosInitialLeave => p!("CardsDowngrade", 1),
        WellspringInitialBottle => p!("PotionsGain", 1),
        WellspringInitialBathe => { p!("CardsRemove", 1); subject!("CursesGain", v::wellspring::BATHE_CURSES, S::Card(CardId::Guilty)); }
        WhisperingHollowInitialGold => { p!("GoldCost", price()?); p!("PotionsGain", 2); }
        WhisperingHollowInitialHug => { p!("HpCost", v::whispering_hollow::HP_LOSS); p!("CardsTransform", 1); }
        WoodCarvingsInitialBird => { p!("CardsTransform", 1); subject!("CardsGain", 1, S::Card(CardId::Peck)); }
        WoodCarvingsInitialSnake => { enchant!(1, 1, Slither); }
        WoodCarvingsInitialTorus => { p!("CardsTransform", 1); subject!("CardsGain", 1, S::Card(CardId::ToricToughness)); }
        ZenWeaverInitialBreathingTechniques => {
            p!("GoldCost", v::zen_weaver::BREATHING_TECHNIQUES_COST); subject!("CardsGain", 1, S::Card(CardId::Enlightenment));
        }
        // 0.113.0 events: WaterfallOfObviousSecrets.cs:25-85, WuppyInTrouble.cs:43-120,
        // MuseumOfTorture.cs:38-113, ShrineOfTheWarlord.cs:17-64, ThermaeNonupeipe.cs:34-117.
        WaterfallOfObviousSecretsInitialEnter | MuseumOfTortureInitialContinue |
        MuseumOfTortureLockedContinue => p!("Continue", 1),
        WaterfallOfObviousSecretsEnterBeNice => subject!("CardsGain", 1, S::Card(CardId::DingyDagger)),
        WaterfallOfObviousSecretsEnterBeatUp => {
            p!("RelicsGain", 1); subject!("CursesGain", v::waterfall_of_obvious_secrets::BEAT_UP_CURSE_COUNT, S::Card(CardId::Guilty));
        }
        WaterfallOfObviousSecretsEnterNegotiate => { p!("GoldCost", v::waterfall_of_obvious_secrets::NEGOTIATE_COST); p!("CardsGain", 1); }
        WaterfallOfObviousSecretsEnterNegotiateLocked => p!("GoldCost", v::waterfall_of_obvious_secrets::NEGOTIATE_COST),
        WuppyInTroubleInitialHelpImmediately => {
            subject!("CursesGain", 1, S::Card(CardId::Injury));
            subject!("RelicsGain", 1, S::Relic(RelicId::Wuppy)); p!("ImmediateWuppyHp", v::wuppy_in_trouble::IMMEDIATE_WUPPY_HP);
        }
        WuppyInTroubleInitialBeCautious => {
            // HpLoss is CurrentHp * 0.05m; Creature.LoseHpInternal (Creature.cs:449) truncates it.
            p!("HpCost", ctx.hp.max(0) / 20);
            subject!("RelicsGain", 1, S::Relic(RelicId::Wuppy)); p!("CautiousWuppyHp", v::wuppy_in_trouble::CAUTIOUS_WUPPY_HP);
        }
        WuppyInTroubleInitialIgnore => p!("PotionsGain", 1),
        MuseumOfTortureDisplayTake => {
            let PublicEventDynamic::Relic(relic) = ctx.dynamic else { return Err("displayed museum relic missing"); };
            subject!("RelicsGain", 1, S::Relic(relic)); p!("CursesGain", 1);
        }
        MuseumOfTortureDisplayBreakOut => p!("MaxHpCost", v::museum_of_torture::MAX_HP),
        ShrineOfTheWarlordInitialTakeWeapon => subject!("CardsGain", 1, S::Card(CardId::MightyWeapon)),
        ShrineOfTheWarlordInitialTakeShield => subject!("CardsGain", 1, S::Card(CardId::MightyShield)),
        ShrineOfTheWarlordInitialTakeWings => {
            subject!("CursesGain", 1, S::Card(CardId::Clumsy)); subject!("RelicsGain", 1, S::Relic(RelicId::MightyWings));
        }
        ThermaeNonupeipeInitialThermalBaths => {
            p!("GoldCost", v::thermae_nonupeipe::THERMAL_BATHS_COST); subject!("RelicsGain", 1, S::Relic(RelicId::BathTowel));
        }
        ThermaeNonupeipeInitialPrivateOasis => { p!("GoldCost", ctx.gold); subject!("RelicsGain", 1, S::Relic(RelicId::BathRobes)); }
        ThermaeNonupeipeInitialDrinkWaters => {
            let PublicEventDynamic::Relic(relic) = ctx.dynamic else { return Err("displayed Thermae relic missing"); };
            p!("HpCost", v::thermae_nonupeipe::DRINK_HP_LOSS);
            subject!("CursesGain", v::thermae_nonupeipe::DRINK_GUILTY_COUNT, S::Card(CardId::Guilty));
            subject!("RelicsGain", 1, S::Relic(relic));
        }
        ZenWeaverInitialEmotionalAwareness => { p!("GoldCost", v::zen_weaver::EMOTIONAL_AWARENESS_COST); p!("CardsRemove", 1); }
        ZenWeaverInitialArachnidAcupuncture => { p!("GoldCost", v::zen_weaver::ARACHNID_ACUPUNCTURE_COST); p!("CardsRemove", 2); }
        _ => return Err("original-DLL event option semantics not ported"),
    }
    Ok(out)
}
