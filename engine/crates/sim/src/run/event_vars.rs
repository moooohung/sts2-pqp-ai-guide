//! The fixed DynamicVars of Models/Events/*.cs in capture A6CC282C (0.113.0): the amount an option offers
//! (its EventOption and description read the var) and the amount its effect applies (the same var). The
//! simulator's event effects and the public preview (event_preview.rs) both read these, so a preview never
//! shows an amount the simulated effect does not apply. Amounts an event rolls or changes at run time
//! (AbyssalBaths Damage, CrystalSphere UncoverFutureCost, gold rolls, UnrestSite Heal, Tablet decipher cost)
//! live in the event state instead.

/// AbyssalBaths.cs: MaxHpVar(2), HealVar(10).
pub mod abyssal_baths { pub const MAX_HP: i32 = 2; pub const HEAL: i32 = 10; }
/// BrainLeech.cs: RipHpLoss 5, RewardCount 1, FromCardChoiceCount 5 (Rip's CardReward of 3 is a literal).
pub mod brain_leech {
    pub const RIP_HP_LOSS: i32 = 5; pub const REWARD_COUNT: i32 = 1; pub const FROM_CARD_CHOICE_COUNT: usize = 5;
    pub const RIP_CARD_CHOICES: usize = 3;
}
/// ByrdonisNest.cs: MaxHpVar(7).
pub mod byrdonis_nest { pub const MAX_HP: i32 = 7; }
/// ColorfulPhilosophers.cs: CardsVar(3), the size of each of its three CardRewards.
pub mod colorful_philosophers { pub const CARDS: usize = 3; }
/// CrystalSphere.cs: UncoverFutureProphesizeCount 3, PaymentPlanCount 6 (the minigame sizes).
pub mod crystal_sphere { pub const UNCOVER_FUTURE_PROPHESIZE_COUNT: i32 = 3; pub const PAYMENT_PLAN_COUNT: i32 = 6; }
/// DenseVegetation.cs: HpLossVar(8).
pub mod dense_vegetation { pub const HP_LOSS: i32 = 8; }
/// DollRoom.cs: TakeTimeHpLoss 5, ExamineHpLoss 15.
pub mod doll_room { pub const TAKE_TIME_HP_LOSS: i32 = 5; pub const EXAMINE_HP_LOSS: i32 = 15; }
/// DrowningBeacon.cs: HpLossVar(13), applied as max HP loss.
pub mod drowning_beacon { pub const HP_LOSS: i32 = 13; }
/// EndlessConveyor.cs: GoldVar(40), GoldenFyshGold 75, ClamRollHeal 10, CaviarMaxHp 4.
pub mod endless_conveyor {
    pub const GOLD: i32 = 40; pub const GOLDEN_FYSH_GOLD: i32 = 75; pub const CLAM_ROLL_HEAL: i32 = 10;
    pub const CAVIAR_MAX_HP: i32 = 4;
}
/// FieldOfManSizedHoles.cs: CardsVar(2), the cards Resist removes.
pub mod field_of_man_sized_holes { pub const CARDS: usize = 2; }
/// JungleMazeAdventure.cs: SoloHp 18.
pub mod jungle_maze_adventure { pub const SOLO_HP: i32 = 18; }
/// MorphicGrove.cs: MaxHpVar(5).
pub mod morphic_grove { pub const MAX_HP: i32 = 5; }
/// MuseumOfTorture.cs: MaxHpVar(10), lost by Break Out.
pub mod museum_of_torture { pub const MAX_HP: i32 = 10; }
/// PotionCourier.cs: FoulPotions 3.
pub mod potion_courier { pub const FOUL_POTIONS: usize = 3; }
/// RanwidTheElder.cs: GoldVar(100).
pub mod ranwid_the_elder { pub const GOLD: i32 = 100; }
/// RoomFullOfCheese.cs: DamageVar(14).
pub mod room_full_of_cheese { pub const DAMAGE: i32 = 14; }
/// RoundTeaParty.cs: DamageVar(11).
pub mod round_tea_party { pub const DAMAGE: i32 = 11; }
/// SapphireSeed.cs: HealVar(9).
pub mod sapphire_seed { pub const HEAL: i32 = 9; }
/// SelfHelpBook.cs: Enchantment1/2/3Amount 2.
pub mod self_help_book { pub const ENCHANTMENT_AMOUNT: i32 = 2; }
/// SpiritGrafter.cs: RejectionHpLoss 10, LetItInHealAmount 25.
pub mod spirit_grafter { pub const REJECTION_HP_LOSS: i32 = 10; pub const LET_IT_IN_HEAL_AMOUNT: i32 = 25; }
/// StoneOfAllTime.cs: DrinkMaxHpGain 10, PushHpLoss 6, PushVigorousAmount 8.
pub mod stone_of_all_time {
    pub const DRINK_MAX_HP_GAIN: i32 = 10; pub const PUSH_HP_LOSS: i32 = 6; pub const PUSH_VIGOROUS_AMOUNT: i32 = 8;
}
/// SunkenStatue.cs: HpLoss 7.
pub mod sunken_statue { pub const HP_LOSS: i32 = 7; }
/// Symbiote.cs: CardsVar(1), the cards Kill With Fire transforms.
pub mod symbiote { pub const CARDS: usize = 1; }
/// TabletOfTruth.cs: SmashHPGain 20.
pub mod tablet_of_truth { pub const SMASH_HP_GAIN: i32 = 20; }
/// TeaMaster.cs: BoneTeaCost 50, EmberTeaCost 150.
pub mod tea_master { pub const BONE_TEA_COST: i32 = 50; pub const EMBER_TEA_COST: i32 = 150; }
/// TheLanternKey.cs: GoldVar(100).
pub mod the_lantern_key { pub const GOLD: i32 = 100; }
/// TheLegendsWereTrue.cs: DamageVar(8).
pub mod the_legends_were_true { pub const DAMAGE: i32 = 8; }
/// ThermaeNonupeipe.cs: ThermalBathsCost 88, DrinkHpLoss 31, DrinkGuiltyCount 3.
pub mod thermae_nonupeipe {
    pub const THERMAL_BATHS_COST: i32 = 88; pub const DRINK_HP_LOSS: i32 = 31; pub const DRINK_GUILTY_COUNT: i32 = 3;
}
/// ThisOrThat.cs: HpLossVar(6).
pub mod this_or_that { pub const HP_LOSS: i32 = 6; }
/// TinkerTime.cs DamageVar(12), BlockVar(8), ViolenceHits 3, EnergizedEnergy 2, WisdomCards 3, CuriousReduction 1,
/// and the rider amounts of the Mad Science card it builds (MadScience.cs: Sapping 2/2, Choking 6, Expertise 2/2).
pub mod tinker_time {
    pub const DAMAGE: i32 = 12; pub const BLOCK: i32 = 8; pub const VIOLENCE_HITS: i32 = 3;
    pub const ENERGIZED_ENERGY: i32 = 2; pub const WISDOM_CARDS: i32 = 3; pub const CURIOUS_REDUCTION: i32 = 1;
    pub const SAPPING_WEAK: i32 = 2; pub const SAPPING_VULNERABLE: i32 = 2; pub const CHOKING_DAMAGE: i32 = 6;
    pub const EXPERTISE_STRENGTH: i32 = 2; pub const EXPERTISE_DEXTERITY: i32 = 2;
}
/// TrashHeap.cs: HpLossVar(8), GoldVar(100).
pub mod trash_heap { pub const HP_LOSS: i32 = 8; pub const GOLD: i32 = 100; }
/// UnrestSite.cs: MaxHpLoss 8.
pub mod unrest_site { pub const MAX_HP_LOSS: i32 = 8; }
/// WaterfallOfObviousSecrets.cs: NegotiateCostKey 70, BeatUpCurseCount 2.
pub mod waterfall_of_obvious_secrets { pub const NEGOTIATE_COST: i32 = 70; pub const BEAT_UP_CURSE_COUNT: i32 = 2; }
/// WaterloggedScriptorium.cs: MaxHpVar(6), GoldVar(55), PricklySpongeGold 120, CardsVar(2).
pub mod waterlogged_scriptorium {
    pub const MAX_HP: i32 = 6; pub const GOLD: i32 = 55; pub const PRICKLY_SPONGE_GOLD: i32 = 120; pub const CARDS: usize = 2;
}
/// WelcomeToWongos.cs: BargainBinCost 100, FeaturedItemCost 200, MysteryBoxCost 300, MysteryBoxRelicCount 3,
/// MysteryBoxCombatCount 5 (the Wongo's Mystery Ticket it sells: three relics after five combats).
pub mod welcome_to_wongos {
    pub const BARGAIN_BIN_COST: i32 = 100; pub const FEATURED_ITEM_COST: i32 = 200; pub const MYSTERY_BOX_COST: i32 = 300;
    pub const MYSTERY_BOX_RELIC_COUNT: i32 = 3; pub const MYSTERY_BOX_COMBAT_COUNT: i32 = 5;
}
/// Wellspring.cs: BatheCurses 1.
pub mod wellspring { pub const BATHE_CURSES: i32 = 1; }
/// WhisperingHollow.cs: HpLossVar(9).
pub mod whispering_hollow { pub const HP_LOSS: i32 = 9; }
/// WuppyInTrouble.cs: ImmediateWuppyHp 60, CautiousWuppyHp 30.
pub mod wuppy_in_trouble { pub const IMMEDIATE_WUPPY_HP: i32 = 60; pub const CAUTIOUS_WUPPY_HP: i32 = 30; }
/// ZenWeaver.cs: BreathingTechniquesCost 25, EmotionalAwarenessCost 125, ArachnidAcupunctureCost 250.
pub mod zen_weaver {
    pub const BREATHING_TECHNIQUES_COST: i32 = 25; pub const EMOTIONAL_AWARENESS_COST: i32 = 125;
    pub const ARACHNID_ACUPUNCTURE_COST: i32 = 250;
}
