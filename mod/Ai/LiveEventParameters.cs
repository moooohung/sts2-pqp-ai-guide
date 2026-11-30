using HarmonyLib;
using MegaCrit.Sts2.Core.Entities.Cards;
using MegaCrit.Sts2.Core.Entities.Players;
using MegaCrit.Sts2.Core.Events;
using MegaCrit.Sts2.Core.Models;
using MegaCrit.Sts2.Core.Models.Events;

namespace HumanPlayRecorder.Ai;

// The public consequences the native encoder lists under each event option: sts2_native sim/src/run/event_preview.rs
// (public_event_parameters, as EffectParameter rows) and encoder/solo.rs event_option (the EventDescription numbers on
// the option row). Every amount the original event holds in a DynamicVar is read from the live event's DynamicVars
// (the value its option offers and its effect applies), rolled or derived amounts from the live event and player;
// only literals the event's own code passes (DollRoom's choice counts, Trial's rewards) are written here.
public static partial class LiveObservation
{
    sealed class EventContext(EventModel model, Player player, int players)
    {
        public readonly EventModel Model = model;
        public readonly Player Player = player;
        public readonly int Players = players;
        public readonly List<(string Variable, decimal Amount, string Timing, Id? Subject)> Parameters = [];
        public void P(string variable, decimal amount, string timing = "Immediate", Id? subject = null) =>
            Parameters.Add((variable, amount, timing, subject));
        public void S(string variable, decimal amount, Id subject) => P(variable, amount, subject: subject);
        public void Enchant(int cards, int amount, string enchantment)
        {
            S("CardsEnchant", cards, I("EnchantmentId", enchantment));
            S("EnchantmentAmount", amount, I("EnchantmentId", enchantment));
        }
        public decimal Var(string name) => Model.DynamicVars[name].BaseValue;
        // The option's own displayed amount (native EventDescription) and its lanes on the option row.
        public (int? HpCost, int? MaxHpCost, int? GoldCost, decimal? Amount, string? Effect) Description;
    }
    // The events' own state their options show. Each field is named and typed here, so the start-up self-check finds
    // it with its type and charges it to the event advice that reads it.
    static class EventState
    {
        internal static readonly AccessTools.FieldRef<TabletOfTruth, int> DecipherCount =
            AccessTools.FieldRefAccess<TabletOfTruth, int>("_decipherCount");
        internal static readonly AccessTools.FieldRef<TinkerTime, CardType> ChosenCardType =
            AccessTools.FieldRefAccess<TinkerTime, CardType>("_chosenCardType");
        internal static readonly AccessTools.FieldRef<MuseumOfTorture, RelicModel> OfferedRelic =
            AccessTools.FieldRefAccess<MuseumOfTorture, RelicModel>("_offeredRelic");
        internal static readonly AccessTools.FieldRef<ColossalFlower, int> NumberOfDigs =
            AccessTools.FieldRefAccess<ColossalFlower, int>("_numberOfDigs");
        internal static readonly int[] PrizeDamage = AccessTools.StaticFieldRefAccess<ColossalFlower, int[]>("_prizeDamage");
        internal static readonly string[] PrizeKeys = AccessTools.StaticFieldRefAccess<ColossalFlower, string[]>("_prizeKeys");
    }
    static Id Card(string id) => I("CardId", id);
    static Id RelicId(string id) => I("RelicId", id);

    static readonly Dictionary<string, Action<EventContext>> EventTable = BuildEventTable();
    static Dictionary<string, Action<EventContext>> BuildEventTable()
    {
        var t = new Dictionary<string, Action<EventContext>>(StringComparer.Ordinal);
        void Add(Action<EventContext> fill, params string[] options) { foreach (var o in options) t[o.ToUpperInvariant()] = fill; }
        Add(c => c.P("Continue", 1), "AbyssalBathsAllExitBaths", "EndlessConveyorGrabSomethingOffTheBeltLeave",
            "RelicTraderProceed", "TabletOfTruthDecipherGiveUp", "SelfHelpBookInitialNoOptions",
            "FakeMerchantNFakeMerchantOnProceedButtonReleased", "TheArchitectDialogueCurrentLineIndex",
            "WaterfallOfObviousSecretsInitialEnter", "MuseumOfTortureInitialContinue", "MuseumOfTortureLockedContinue",
            "TinkerTimeInitialChooseCardType", "TrialInitialAccept", "TrialInitialReject", "TrialRejectAccept");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.Damage.IntValue); c.P("MaxHpGain", c.Model.DynamicVars.MaxHp.BaseValue); },
            "AbyssalBathsInitialImmerse", "AbyssalBathsAllLinger");
        Add(c => c.P("Heal", c.Model.DynamicVars.Heal.IntValue), "AbyssalBathsInitialAbstain");
        Add(c => { c.P("CardsRemove", 2); c.S("CardsGain", 1, Card("UltimateStrike")); }, "AmalgamatorInitialCombineStrikes");
        Add(c => { c.P("CardsRemove", 2); c.S("CardsGain", 1, Card("UltimateDefend")); }, "AmalgamatorInitialCombineDefends");
        Add(c => c.P("CardsTransform", 1), "AromaOfChaosInitialLetGo");
        Add(c => c.P("CardsUpgrade", 1), "EndlessConveyorInitialObserveChef", "AromaOfChaosInitialMaintainControl",
            "DoorsOfLightAndDarkInitialLight");
        foreach (var (option, reward) in new[] { ("BattlewornDummyInitialSetting1", ("PotionsGain", 1)),
                     ("BattlewornDummyInitialSetting2", ("CardsUpgrade", 2)), ("BattlewornDummyInitialSetting3", ("RelicsGain", 1)) })
            Add(c => { c.P("Combat", 1); c.P("VictoryTurnLimit", 3); c.P(reward.Item1, reward.Item2, "AfterVictory"); }, option);
        // BrainLeech.Rip: RewardCount card rewards of 3 (a literal in Rip); ShareKnowledge: pick from FromCardChoiceCount.
        Add(c => { c.P("HpCost", c.Var("RipHpLoss")); c.P("CardsGain", c.Var("RewardCount"), "OnSelection"); c.P("CardChoices", 3); },
            "BrainLeechInitialRip");
        Add(c => { c.P("CardsGain", c.Var("CardChoiceCount"), "OnSelection"); c.P("CardChoices", c.Var("FromCardChoiceCount")); },
            "BrainLeechInitialShareKnowledge");
        Add(c => c.S("CardsGain", 1, Card("Exterminate")), "BugslayerInitialExtermination");
        Add(c => c.S("CardsGain", 1, Card("Squash")), "BugslayerInitialSquash");
        Add(c => c.P("MaxHpGain", c.Var("MaxHp")), "ByrdonisNestInitialEat");
        Add(c => c.S("CardsGain", 1, Card("ByrdonisEgg")), "ByrdonisNestInitialTake");
        // Three CardRewards (a literal list of three) of Cards cards each.
        Add(c => { c.P("CardsGain", 3, "OnSelection"); c.P("CardChoices", c.Var("Cards")); }, "ColorfulPhilosophersInitialCardPoolEnergyColorNameToUpperInvariant");
        Add(c => { c.P("GoldCost", c.Var("UncoverFutureCost")); c.P("DivinationsGain", c.Var("UncoverFutureProphesizeCount")); },
            "CrystalSphereInitialUncoverFuture");
        Add(c => { c.S("CursesGain", 1, Card("Debt")); c.P("DivinationsGain", c.Var("PaymentPlanCount")); }, "CrystalSphereInitialPaymentPlan");
        Add(c => c.P("DivinationsCost", 1), "CrystalSphereCrystalSphereMinigameCellClicked");
        Add(c => c.P("RelicsGain", 1), "DollRoomTakeTake", "DollRoomInitialRandom");
        Add(c => c.P("Locked", 1), "OrobasInitialOptionPool3Locked", "GraveOfTheForgottenInitialConfrontLocked",
            "SelfHelpBookInitialReadTheBackLocked", "SelfHelpBookInitialReadPassageLocked",
            "SelfHelpBookInitialReadEntireBookLocked", "StoneOfAllTimeInitialLiftLocked", "StoneOfAllTimeInitialPushLocked",
            "SymbioteInitialApproachLocked", "WoodCarvingsInitialSnakeLocked", "ZenWeaverInitialLocked",
            "RanwidTheElderInitialPotionLocked", "RanwidTheElderInitialRelicLocked");
        Add(c => {
            int gold = c.Model.DynamicVars.Gold.IntValue;
            c.P("HpCost", c.Model.DynamicVars.HpLoss.BaseValue); c.P("GoldGain", gold);
            c.Description = ((int)c.Model.DynamicVars.HpLoss.BaseValue, null, null, gold, "EventEffectGainGold");
        }, "DenseVegetationInitialTrudgeOn");
        Add(c => {
            int heal = (int)c.Model.DynamicVars.Heal.BaseValue;
            c.P("Heal", heal); c.P("Combat", 1, "OnSelection");
            c.Description = (null, null, null, heal, "EventEffectHeal");
        }, "DenseVegetationInitialRest");
        Add(c => c.P("Combat", 1), "DenseVegetationRestFight");
        Add(c => { c.P("HpCost", c.Var("TakeTimeHpLoss")); c.P("RelicsGain", 1, "OnSelection"); c.P("RelicChoices", 2); }, "DollRoomInitialTakeSomeTime");
        Add(c => { c.P("HpCost", c.Var("ExamineHpLoss")); c.P("RelicsGain", 1, "OnSelection"); c.P("RelicChoices", 3); }, "DollRoomInitialExamine");
        Add(c => c.P("CardsRemove", 1), "DoorsOfLightAndDarkInitialDark", "SlipperyBridgeInitialOvercome");
        Add(c => c.S("PotionsGain", 1, I("PotionId", "Glowwaterpotion")), "DrowningBeaconInitialBottle");
        Add(c => { c.P("MaxHpCost", c.Var("HpLoss")); c.S("RelicsGain", 1, RelicId("FresnelLens")); }, "DrowningBeaconInitialClimb");
        Add(c => c.P("GoldCost", c.Var("Gold")), "EndlessConveyorAllLocked");
        Add(c => {
            int cost = FakeMerchant.relicCost;
            c.P("GoldCost", cost); c.P("RelicsGain", 1);
            c.Description = (null, null, cost, null, "EventEffectLoseGold");
        }, "FakeMerchantNFakeMerchantMerchantRelicEntry");
        Add(c => { c.P("CardsRemove", c.Var("Cards")); c.S("CursesGain", 1, Card("Normality")); }, "FieldOfManSizedHolesInitialResist");
        Add(c => c.Enchant(1, 1, "PerfectFit"), "FieldOfManSizedHolesInitialEnterYourHole");
        Add(c => { c.S("CursesGain", 1, Card("Decay")); c.Enchant(1, 1, "SoulsPower"); }, "GraveOfTheForgottenInitialConfront");
        Add(c => c.S("RelicsGain", 1, RelicId("ForgottenSoul")), "GraveOfTheForgottenInitialAccept");
        Add(c => c.S("CardsGain", 1, I("CardType", "Power")), "InfestedAutomatonInitialStudy");
        Add(c => { c.P("CardsGain", 1); c.P("CardEnergyCost", 0); }, "InfestedAutomatonInitialTouchCore");
        Add(c => {
            decimal gold = c.Var("SoloGold");
            c.P("GoldGain", gold); c.P("HpCost", c.Var("SoloHp"));
            c.Description = ((int)c.Var("SoloHp"), null, null, gold, "EventEffectGainGold");
        }, "JungleMazeAdventureInitialSoloQuest");
        Add(c => {
            decimal gold = c.Var("JoinForcesGold");
            c.P("GoldGain", gold);
            c.Description = (null, null, null, gold, "EventEffectGainGold");
        }, "JungleMazeAdventureInitialJoinForces");
        Add(c => { c.S("CursesGain", 1, Card("Decay")); c.S("RelicsGain", 1, RelicId("LostWisp")); }, "LostWispInitialClaim");
        Add(c => {
            int gold = c.Model.DynamicVars.Gold.IntValue;
            c.P("GoldGain", gold); c.Description = (null, null, null, gold, "EventEffectGainGold");
        }, "LostWispInitialSearch");
        Add(c => { c.P("CardsRemove", 2); c.S("CursesGain", 1, Card("SporeMind")); }, "LuminousChoirInitialReachIntoTheFlesh");
        Add(c => { c.P("GoldCost", c.Model.DynamicVars.Gold.IntValue); c.P("RelicsGain", 1); }, "LuminousChoirInitialOfferTribute");
        Add(c => c.P("GoldCost", c.Model.DynamicVars.Gold.IntValue), "LuminousChoirInitialOfferTributeLocked");
        Add(c => c.P("MaxHpGain", c.Model.DynamicVars.MaxHp.BaseValue), "MorphicGroveInitialLoner");
        Add(c => { c.P("GoldCost", c.Player.Gold); c.P("CardsTransform", 2); }, "MorphicGroveInitialGroup");
        Add(c => c.S("PotionsGain", c.Var("FoulPotions"), I("PotionId", "Foulpotion")), "PotionCourierInitialGrabPotions");
        Add(c => c.P("PotionsGain", 1), "PotionCourierInitialRansack", "WellspringInitialBottle", "WuppyInTroubleInitialIgnore");
        Add(c => { c.S("CursesGain", 1, Card("Injury")); c.P("RelicsGain", 1); }, "PunchOffInitialNab");
        Add(c => { c.P("Combat", 1); c.P("RelicsGain", 1, "AfterVictory"); c.P("PotionsGain", 1, "AfterVictory"); },
            "PunchOffInitialICanTakeThem", "PunchOffICanTakeThemFight");
        Add(c => { c.P("GoldCost", c.Var("Gold")); c.P("RelicsGain", 1); }, "RanwidTheElderInitialGold");
        Add(c => { c.P("PotionsCost", 1); c.P("RelicsGain", 1); }, "RanwidTheElderInitialPotion");
        Add(c => { c.P("RelicsCost", 1); c.P("RelicsGain", 2); }, "RanwidTheElderInitialRelic");
        Add(c => { c.P("CardsDowngrade", 2); c.P("CardsUpgrade", 4); }, "ReflectionsInitialTouchAMirror");
        Add(c => { c.P("CardsDuplicate", c.Player.Deck.Cards.Count); c.S("CursesGain", 1, Card("BadLuck")); }, "ReflectionsInitialShatter");
        Add(c => { c.P("RelicsCost", 1); c.P("RelicsGain", 1); }, "RelicTraderInitialTop", "RelicTraderInitialMiddle", "RelicTraderInitialBottom");
        Add(c => { c.P("CardsGain", 2, "OnSelection"); c.P("CardChoices", 8); }, "RoomFullOfCheeseInitialGorge");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.Damage.BaseValue); c.S("RelicsGain", 1, RelicId("ChosenCheese")); }, "RoomFullOfCheeseInitialSearch");
        Add(c => { c.P("Heal", c.Player.Creature.MaxHp - c.Player.Creature.CurrentHp); c.S("RelicsGain", 1, RelicId("RoyalPoison")); }, "RoundTeaPartyInitialEnjoyTea");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.Damage.BaseValue, "OnSelection"); c.P("RelicsGain", 1, "OnSelection"); }, "RoundTeaPartyInitialPickFight");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.Damage.BaseValue); c.P("RelicsGain", 1); }, "RoundTeaPartyPickFightContinueFight");
        Add(c => { c.P("Heal", c.Var("Heal")); c.P("CardsUpgrade", 1); }, "SapphireSeedInitialEat");
        Add(c => c.Enchant(1, 1, "Sown"), "SapphireSeedInitialPlant");        Add(c => {
            int heal = c.Model.DynamicVars.Heal.IntValue;
            c.P("Heal", heal); c.Description = (null, null, null, heal, "EventEffectHeal");
        }, "SpiralingWhirlpoolInitialDrink");
        Add(c => c.Enchant(1, 1, "Spiral"), "SpiralingWhirlpoolInitialObserve");
        Add(c => { c.P("Heal", c.Var("LetItInHealAmount")); c.S("CardsGain", 1, Card("Metamorphosis")); }, "SpiritGrafterInitialLetItIn");
        Add(c => { c.P("HpCost", c.Var("RejectionHpLoss")); c.P("CardsUpgrade", 1); }, "SpiritGrafterInitialRejection");
        Add(c => { c.P("PotionsCost", 1); c.P("MaxHpGain", c.Var("DrinkMaxHpGain")); }, "StoneOfAllTimeInitialLift");
        Add(c => { c.P("HpCost", c.Var("PushHpLoss")); c.Enchant(1, (int)c.Var("PushVigorousAmount"), "Vigorous"); }, "StoneOfAllTimeInitialPush");
        Add(c => c.S("RelicsGain", 1, RelicId("SwordOfStone")), "SunkenStatueInitialGrabSword");
        Add(c => {
            int gold = (int)c.Model.DynamicVars.Gold.BaseValue, hp = (int)c.Var("HpLoss");
            c.P("HpCost", hp); c.P("GoldGain", gold); c.Description = (hp, null, null, gold, "EventEffectGainGold");
        }, "SunkenStatueInitialDiveIntoWater");
        Add(c => {
            int gold = (int)c.Var("SmallChestGold");
            c.P("GoldGain", gold); c.Description = (null, null, null, gold, "EventEffectGainGold");
        }, "SunkenTreasuryInitialFirstChest");
        Add(c => {
            int gold = (int)c.Var("LargeChestGold");
            c.P("GoldGain", gold); c.S("CursesGain", 1, Card("Greed")); c.Description = (null, null, null, gold, "EventEffectGainGold");
        }, "SunkenTreasuryInitialSecondChest");
        Add(c => c.Enchant(1, 1, "Corrupted"), "SymbioteInitialApproach");
        Add(c => c.P("CardsTransform", c.Var("Cards")), "SymbioteInitialKillWithFire");
        Add(c => c.P("Heal", c.Var("SmashHPGain")), "TabletOfTruthInitialSmash");
        Add(c => {
            int cost = (int)c.Var("DecipherMaxHpLoss");
            c.P("MaxHpCost", cost);
            c.P("CardsUpgrade", EventState.DecipherCount((TabletOfTruth)c.Model) == 4
                ? c.Player.Deck.Cards.Count(card => card.CurrentUpgradeLevel == 0 && card.IsUpgradable) : 1);
            c.Description = (null, cost, null, null, "EventEffectLoseMaxHp");
        }, "TabletOfTruthInitialDecipher1", "TabletOfTruthDecipherDecipherCountDecipher");
        Add(c => { c.P("GoldCost", c.Var("BoneTeaCost")); c.S("RelicsGain", 1, RelicId("BoneTea")); }, "TeaMasterInitialBoneTea");
        Add(c => c.P("GoldCost", c.Var("BoneTeaCost")), "TeaMasterInitialBoneTeaLocked");
        Add(c => { c.P("GoldCost", c.Var("EmberTeaCost")); c.S("RelicsGain", 1, RelicId("EmberTea")); }, "TeaMasterInitialEmberTea");
        Add(c => c.P("GoldCost", c.Var("EmberTeaCost")), "TeaMasterInitialEmberTeaLocked");
        Add(c => c.S("RelicsGain", 1, RelicId("TeaOfDiscourtesy")), "TeaMasterInitialTeaOfDiscourtesy");
        Add(c => c.P("WinRun", 1), "TheArchitectProceed");
        Add(c => { c.P("PotionsCost", 1); c.P("CardsGain", 1, "OnSelection"); c.P("CardChoices", 3); c.P("CardsUpgrade", 1, "OnSelection"); },
            "TheFutureOfPotionsInitialPotion");
        Add(c => c.P("GoldGain", c.Var("Gold")), "TheLanternKeyInitialReturnTheKey", "TheLanternKeyDoneReturnTheKey");
        Add(c => { c.P("Combat", 1); c.P("CardsGain", 1, "AfterVictory", Card("LanternKey")); },
            "TheLanternKeyInitialKeepTheKey", "TheLanternKeyKeepTheKeyFight");
        Add(c => c.S("CardsGain", 1, Card("SpoilsMap")), "TheLegendsWereTrueInitialNabTheMap");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.Damage.BaseValue); c.P("PotionsGain", 1); }, "TheLegendsWereTrueInitialSlowlyFindAnExit");
        Add(c => {
            int gold = c.Model.DynamicVars.Gold.IntValue, hp = c.Model.DynamicVars.HpLoss.IntValue;
            c.P("HpCost", hp); c.P("GoldGain", gold); c.Description = (hp, null, null, gold, "EventEffectGainGold");
        }, "ThisOrThatInitialPlain");
        Add(c => { c.P("RelicsGain", 1); c.S("CursesGain", 1, Card("Clumsy")); }, "ThisOrThatInitialOrnate");
        Add(c => { c.S("CardType", 1, I("CardType", "Attack")); c.P("Damage", c.Model.DynamicVars.Damage.BaseValue, "OnSelection"); }, "TinkerTimeChooseCardTypeAttack");
        Add(c => { c.S("CardType", 1, I("CardType", "Skill")); c.P("Block", c.Model.DynamicVars.Block.BaseValue, "OnSelection"); }, "TinkerTimeChooseCardTypeSkill");
        Add(c => { c.S("CardType", 1, I("CardType", "Power")); c.P("Continue", 1); }, "TinkerTimeChooseCardTypePower");
        foreach (var rider in new[] { "Chaos", "Choking", "Curious", "Energized", "Expertise", "Improvement", "Sapping", "Violence", "Wisdom" })
            Add(c => {
                c.S("CardsGain", 1, Card("MadScience")); c.P("CardEnergyCost", 1);
                switch (EventState.ChosenCardType((TinkerTime)c.Model)) {
                    case CardType.Attack: c.P("Damage", c.Model.DynamicVars.Damage.BaseValue); break;
                    case CardType.Skill: c.P("Block", c.Model.DynamicVars.Block.BaseValue); break;
                }
                switch (rider) {
                    case "Sapping": c.P("WeakPower", c.Var("SappingWeak")); c.P("VulnerablePower", c.Var("SappingVulnerable")); break;
                    case "Violence": c.P("Repeat", c.Var("ViolenceHits")); break;
                    case "Choking": c.P("StranglePower", c.Var("ChokingDamage")); break;
                    case "Energized": c.P("Energy", c.Var("EnergizedEnergy")); break;
                    case "Wisdom": c.P("Cards", c.Var("WisdomCards")); break;
                    case "Expertise": c.P("StrengthPower", c.Var("ExpertiseStrength")); c.P("DexterityPower", c.Var("ExpertiseDexterity")); break;
                    case "Curious": c.P("CuriousReduction", c.Var("CuriousReduction")); break;
                    case "Chaos": c.P("CardsGenerate", 1, "FutureCombat"); c.P("GeneratedCardEnergyCost", 0, "FutureCombat"); break;
                    case "Improvement": c.P("ImprovementPower", 1, "FutureCombat"); break;
                }
            }, "TinkerTimeChooseRider" + rider);
        Add(c => { c.P("HpCost", c.Model.DynamicVars.HpLoss.IntValue); c.P("RelicsGain", 1); }, "TrashHeapInitialDiveIn");
        Add(c => { c.P("GoldGain", c.Var("Gold")); c.P("CardsGain", 1); }, "TrashHeapInitialGrab");
        Add(c => c.P("AbandonRun", 1, "Confirmation"), "TrialRejectDoubleDown");
        Add(c => { c.S("CursesGain", 1, Card("Regret")); c.P("RelicsGain", 2); }, "TrialMerchantGuilty");
        Add(c => { c.S("CursesGain", 1, Card("Shame")); c.P("CardsUpgrade", 2); }, "TrialMerchantInnocent");
        Add(c => c.P("Heal", 10), "TrialNobleGuilty");
        Add(c => { c.S("CursesGain", 1, Card("Regret")); c.P("GoldGain", 300); }, "TrialNobleInnocent");
        Add(c => { c.S("CursesGain", 1, Card("Doubt")); c.P("CardsGain", 2, "OnSelection"); c.P("CardChoices", 3); }, "TrialNondescriptGuilty");
        Add(c => { c.S("CursesGain", 1, Card("Doubt")); c.P("CardsTransform", 2); }, "TrialNondescriptInnocent");
        Add(c => {
            int heal = (int)c.Model.DynamicVars.Heal.BaseValue;
            c.P("Heal", heal); c.S("CursesGain", 1, Card("PoorSleep")); c.Description = (null, null, null, heal, "EventEffectHeal");
        }, "UnrestSiteInitialRest");
        Add(c => { c.P("MaxHpCost", c.Var("MaxHpLoss")); c.P("RelicsGain", 1); }, "UnrestSiteInitialKill");
        Add(c => {
            int keys = c.Player.Deck.Cards.Count(card => card.Id.Entry == "LANTERN_KEY");
            bool initial = (c.Model.Description ?? c.Model.InitialDescription).LocEntryKey.Contains(".pages.INITIAL.", StringComparison.Ordinal);
            c.S("CardsRemove", c.Players == 1 && initial ? Math.Min(keys, 1) : keys, Card("LanternKey"));
            c.S("RelicsGain", 1, RelicId("HistoryCourse"));
        }, "WarHistorianRepyInitialUnlockCage");
        Add(c => {
            int keys = c.Player.Deck.Cards.Count(card => card.Id.Entry == "LANTERN_KEY");
            bool initial = (c.Model.Description ?? c.Model.InitialDescription).LocEntryKey.Contains(".pages.INITIAL.", StringComparison.Ordinal);
            c.S("CardsRemove", c.Players == 1 && initial ? Math.Min(keys, 1) : keys, Card("LanternKey"));
            c.P("RelicsGain", 2); c.P("PotionsGain", 2);
        }, "WarHistorianRepyInitialUnlockChest");
        Add(c => c.P("MaxHpGain", c.Var("MaxHp")), "WaterloggedScriptoriumInitialBloodyInk");
        Add(c => { c.P("GoldCost", c.Var("Gold")); c.Enchant(1, 1, "Steady"); }, "WaterloggedScriptoriumInitialTentacleQuill");
        Add(c => c.P("GoldCost", c.Var("Gold")), "WaterloggedScriptoriumInitialTentacleQuillLocked");
        Add(c => { c.P("GoldCost", c.Var("PricklySpongeGold")); c.Enchant((int)c.Var("Cards"), 1, "Steady"); },
            "WaterloggedScriptoriumInitialPricklySponge");
        Add(c => c.P("GoldCost", c.Var("PricklySpongeGold")), "WaterloggedScriptoriumInitialPricklySpongeLocked");
        Add(c => { c.P("GoldCost", c.Var("BargainBinCost")); c.P("RelicsGain", 1); }, "WelcomeToWongosInitialBargainBin");
        Add(c => c.P("GoldCost", c.Var("BargainBinCost")), "WelcomeToWongosInitialBargainBinLocked");
        Add(c => { c.P("GoldCost", c.Var("FeaturedItemCost")); c.P("RelicsGain", 1); }, "WelcomeToWongosInitialFeaturedItem");
        Add(c => c.P("GoldCost", c.Var("FeaturedItemCost")), "WelcomeToWongosInitialFeaturedItemLocked");
        Add(c => { c.P("GoldCost", c.Var("MysteryBoxCost")); c.P("RelicsGain", c.Var("MysteryBoxRelicCount"), "FutureCombat");
            c.P("Combats", c.Var("MysteryBoxCombatCount")); }, "WelcomeToWongosInitialMysteryBox");
        Add(c => c.P("GoldCost", c.Var("MysteryBoxCost")), "WelcomeToWongosInitialMysteryBoxLocked");
        Add(c => c.P("CardsDowngrade", 1), "WelcomeToWongosInitialLeave");
        Add(c => { c.P("CardsRemove", 1); c.S("CursesGain", c.Var("BatheCurses"), Card("Guilty")); }, "WellspringInitialBathe");
        Add(c => { c.P("GoldCost", c.Model.DynamicVars.Gold.IntValue); c.P("PotionsGain", 2); }, "WhisperingHollowInitialGold");
        Add(c => { c.P("HpCost", c.Model.DynamicVars.HpLoss.IntValue); c.P("CardsTransform", 1); }, "WhisperingHollowInitialHug");
        Add(c => { c.P("CardsTransform", 1); c.S("CardsGain", 1, Card("Peck")); }, "WoodCarvingsInitialBird");
        Add(c => c.Enchant(1, 1, "Slither"), "WoodCarvingsInitialSnake");
        Add(c => { c.P("CardsTransform", 1); c.S("CardsGain", 1, Card("ToricToughness")); }, "WoodCarvingsInitialTorus");
        Add(c => { c.P("GoldCost", c.Var("BreathingTechniquesCost")); c.S("CardsGain", 1, Card("Enlightenment")); }, "ZenWeaverInitialBreathingTechniques");
        Add(c => c.S("CardsGain", 1, Card("DingyDagger")), "WaterfallOfObviousSecretsEnterBeNice");
        Add(c => { c.P("RelicsGain", 1); c.S("CursesGain", c.Var("BeatUpCurseCount"), Card("Guilty")); }, "WaterfallOfObviousSecretsEnterBeatUp");
        Add(c => { c.P("GoldCost", c.Var("NegotiateCostKey")); c.P("CardsGain", 1); }, "WaterfallOfObviousSecretsEnterNegotiate");
        Add(c => c.P("GoldCost", c.Var("NegotiateCostKey")), "WaterfallOfObviousSecretsEnterNegotiateLocked");
        Add(c => {
            c.S("CursesGain", 1, Card("Injury")); c.S("RelicsGain", 1, RelicId("Wuppy")); c.P("ImmediateWuppyHp", c.Var("ImmediateWuppyHp"));
        }, "WuppyInTroubleInitialHelpImmediately");
        Add(c => {
            c.P("HpCost", (int)c.Model.DynamicVars.HpLoss.BaseValue);
            c.S("RelicsGain", 1, RelicId("Wuppy")); c.P("CautiousWuppyHp", c.Var("CautiousWuppyHp"));
        }, "WuppyInTroubleInitialBeCautious");
        Add(c => { c.S("RelicsGain", 1, Model(EventState.OfferedRelic((MuseumOfTorture)c.Model))!); c.P("CursesGain", 1); }, "MuseumOfTortureDisplayTake");
        Add(c => c.P("MaxHpCost", c.Model.DynamicVars.MaxHp.BaseValue), "MuseumOfTortureDisplayBreakOut");
        Add(c => c.S("CardsGain", 1, Card("MightyWeapon")), "ShrineOfTheWarlordInitialTakeWeapon");
        Add(c => c.S("CardsGain", 1, Card("MightyShield")), "ShrineOfTheWarlordInitialTakeShield");
        Add(c => { c.S("CursesGain", 1, Card("Clumsy")); c.S("RelicsGain", 1, RelicId("MightyWings")); }, "ShrineOfTheWarlordInitialTakeWings");
        Add(c => { c.P("GoldCost", c.Var("ThermalBathsCost")); c.S("RelicsGain", 1, RelicId("BathTowel")); }, "ThermaeNonupeipeInitialThermalBaths");
        Add(c => { c.P("GoldCost", c.Player.Gold); c.S("RelicsGain", 1, RelicId("BathRobes")); }, "ThermaeNonupeipeInitialPrivateOasis");
        Add(c => {
            c.P("HpCost", c.Var("DrinkHpLoss")); c.S("CursesGain", c.Var("DrinkGuiltyCount"), Card("Guilty"));
            c.S("RelicsGain", 1, Model(((ThermaeNonupeipe)c.Model).DrinkRelic)!);
        }, "ThermaeNonupeipeInitialDrinkWaters");
        Add(c => { c.P("GoldCost", c.Var("EmotionalAwarenessCost")); c.P("CardsRemove", 1); }, "ZenWeaverInitialEmotionalAwareness");
        Add(c => { c.P("GoldCost", c.Var("ArachnidAcupunctureCost")); c.P("CardsRemove", 2); }, "ZenWeaverInitialArachnidAcupuncture");
        return t;
    }

    // Options whose key carries a page or dig counter the native option id spells differently.
    static Action<EventContext>? EventEntry(string eventId, string key)
    {
        string option = key[(key.LastIndexOf('.') + 1)..];
        switch (eventId) {
            case "COLOSSAL_FLOWER":
                int digs = 0;
                return c => {
                    digs = EventState.NumberOfDigs((ColossalFlower)c.Model);
                    int damage = EventState.PrizeDamage[digs];
                    if (option.StartsWith("EXTRACT", StringComparison.Ordinal)) {
                        int gold = (int)c.Var(EventState.PrizeKeys[digs]);
                        c.P("GoldGain", gold); c.Description = (null, null, null, gold, "EventEffectGainGold");
                    } else if (option.StartsWith("REACH_DEEPER", StringComparison.Ordinal)) {
                        c.P("HpCost", damage); c.P("Continue", 1); c.Description = (damage, null, null, null, "EventEffectLoseHp");
                    } else if (option == "POLLINOUS_CORE") {
                        c.P("HpCost", damage); c.S("RelicsGain", 1, RelicId("PollinousCore"));
                        c.Description = (damage, null, null, null, "EventEffectLoseHp");
                    }
                };
            case "SLIPPERY_BRIDGE" when option.StartsWith("HOLD_ON", StringComparison.Ordinal):
                return c => {
                    int damage = (int)c.Var("HpLoss");
                    c.P("HpCost", damage); c.P("Continue", 1); c.Description = (damage, null, null, null, "EventEffectLoseHp");
                };
            case "TABLET_OF_TRUTH" when option.StartsWith("DECIPHER", StringComparison.Ordinal):
                return EventTable["TABLETOFTRUTHINITIALDECIPHER1"];
        }
        return EventTable.GetValueOrDefault(EventKey(key).Replace(".", "").Replace("_", "").ToUpperInvariant());
    }

    static EventContext? EventParameters(EventModel model, EventOption offer, Player player, int players)
    {
        if (EventEntry(model.Id.Entry, offer.TextKey) is not { } fill) return null;
        var context = new EventContext(model, player, players);
        fill(context);
        return context;
    }

    static void EventDescription(Element row, EventContext context)
    {
        if (context.Description is not (var hp, var maxHp, var gold, var amount, { } effect)) return;
        if (hp is { } h) row.N("hp_cost", h);
        if (maxHp is { } m) row.N("max_hp_cost", m);
        if (gold is { } g) row.N("gold_cost", g);
        if (amount is { } a) Fraction(row, a, "amount", "amount_fraction", "amount_fraction_tail");
        row.detail = [row.detail[0], I("EffectId", effect)];
    }

    static void EventParameterRows(Snapshot snapshot, EventContext context, int owner, int parent)
    {
        foreach (var (variable, amount, timing, subject) in context.Parameters) {
            string? effect = variable switch {
                "HpCost" => "EventEffectLoseHp", "MaxHpCost" => "EventEffectLoseMaxHp", "GoldCost" => "EventEffectLoseGold",
                "GoldGain" => "EventEffectGainGold", "MaxHpGain" => "EventEffectGainMaxHp", "Heal" => "EventEffectHeal",
                "CardsGain" => "EventEffectAddCard", "RelicsGain" => "EventEffectAddRelic", _ => null
            };
            var row = new Element("EffectParameter") { owner = owner, parent = parent, model = I("PublicVariable", variable),
                detail = [effect is null ? null : I("EffectId", effect), I("PublicEventTiming", timing), subject] };
            Fraction(row, amount, "amount", "fraction", "fraction_tail");
            snapshot.Add(row);
        }
    }

    // The native whole part and two f32 limbs of an amount the original holds as a decimal (event_preview.rs
    // PublicEventParameter::decimal; JungleMazeAdventure's gold).
    static void Fraction(Element row, decimal value, string whole, string fraction, string tail)
    {
        double v = (double)value, w = Math.Truncate(v);
        row.N(whole, (int)w);
        float f = (float)(v - w), t = (float)(v - w - f);
        if (f != 0 || t != 0) row.Float(fraction, f).Float(tail, t);
    }
}
