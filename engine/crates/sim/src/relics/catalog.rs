//! Combat behavior indexed by identity, never by firing priority. The hook walker supplies
//! the inventory slot. The public audited-ID slice retains its original order and duplicates.
//! Add a module row or use `Id = RelicHooks { ..DEFAULT }` to define small items in one row.
use super::*;

#[derive(Clone, Copy)]
struct Mask { keep: u128, add: u128 }

impl Mask {
    const fn bits(hooks: &[Hook]) -> u128 {
        let mut bits = 0;
        let mut i = 0;
        while i < hooks.len() { bits |= 1u128 << hooks[i] as u32; i += 1; }
        bits
    }
    const fn add(hooks: &[Hook]) -> Self { Self::replace(&[], hooks) }
    const fn only(hooks: &[Hook]) -> Self { Self { keep: 0, add: Self::bits(hooks) } }
    const fn replace(remove: &[Hook], add: &[Hook]) -> Self {
        Self { keep: !Self::bits(remove), add: Self::bits(add) }
    }
}

#[derive(Clone, Copy)]
pub(super) enum GoldGain { Prevent, QuarterBonus }

fn take_generated_card(combat: &mut Combat, _owner: CId, selected: &[KRef]) {
    if let Some(&k) = selected.first() {
        combat.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true);
    }
}

#[derive(Clone, Copy)]
pub(super) struct RelicHooks {
    pub(super) damage_percentage_points: f64,
    pub(super) base_room: Option<fn(&mut Combat, usize)>,
    pub(super) initial_enemy: Option<fn(&mut Combat, usize, CId)>,
    pub(super) enemy_death: Option<fn(&mut Combat, CId, Option<KRef>)>,
    pub(super) after_doom: Option<fn(&mut Combat, CId, &[CId])>,
    pub(super) after_flush: Option<fn(&mut Combat, &[KRef])>,
    pub(super) after_gold: Option<fn(&mut Combat, CId)>,
    pub(super) hand_emptied: Option<fn(&mut Combat, CId)>,
    pub(super) orb_channeled: Option<fn(&mut Combat, usize, CId)>,
    pub(super) potion_inventory: Option<fn(&mut Combat, usize, bool)>,
    pub(super) modify_x: fn(&Combat, CId, KRef, i32) -> i32,
    pub(super) prevent_death: fn(&mut Combat, usize, CId) -> bool,
    pub(super) extra_turn: fn(&Combat, usize) -> Option<bool>,
    pub(super) after_extra_turn: fn(&mut Combat, usize),
    pub(super) after_hand_draw: fn(&mut Combat, usize),
    pub(super) power_received: fn(&mut Combat, usize, CId, PowerId, i32, CId) -> i32,
    pub(super) power_given: fn(&Combat, usize, CId, PowerId, i32, Option<KRef>) -> i32,
    pub(super) power_given_add: Option<fn(&Combat, usize, Option<CId>, PowerId, &mut Option<&'static str>) -> i32>,
    pub(super) late_osty_hp_lost: Option<fn(&Combat, usize, i32, CId, Option<CId>, Props) -> i32>,
    pub(super) play_count: fn(&Combat, usize, CId, KRef, i32) -> i32,
    pub(super) after_play_count: fn(&mut Combat, usize, CId, KRef),
    pub(super) after_preventing_clear: fn(&mut Combat, CId, CId),
    pub(super) hit_count: fn(&Combat, usize, Option<KRef>, i32) -> i32,
    pub(super) arrow: fn(&mut Combat, usize, crate::fool::runtime::ArrowEvent),
    pub(super) observes_skipped_turns: bool,
    pub(super) attributed_exhaust: Option<fn(&mut Combat, usize, KRef, bool) -> bool>,
    mask: Mask,
    pub(super) gold_gain: Option<GoldGain>,
    pub(super) choice: Option<fn(&mut Combat, CId, &[KRef])>,
    pub(super) discard: fn(&mut Combat, CId),
    pub(super) shuffle: Option<fn(&mut Combat, usize, CId)>,
    pub(super) potion_used: Option<fn(&mut Combat, usize, CId)>,
    pub(super) event: fn(&mut Combat, usize, CId, Hook, Ev),
    pub(super) damage_additive: fn(&Combat, CId, Option<CId>, Props, Option<KRef>) -> i32,
    pub(super) damage_multiplicative: fn(&Combat, usize, CId, Option<CId>, Option<CId>, Props, Option<KRef>) -> f64,
    pub(super) block_multiplicative: fn(&Combat, usize, CId, Props, Option<KRef>) -> f64,
    pub(super) after_modifying_block: fn(&mut Combat, usize, Option<KRef>),
    pub(super) hand_draw: fn(&mut Combat, usize, CId, i32, bool) -> i32,
    pub(super) max_energy: fn(&mut Combat, usize, CId, i32) -> i32,
    pub(super) energy_cost: fn(&Combat, usize, CId, KRef, i32, bool) -> i32,
    pub(super) star_cost: fn(&Combat, usize, CId, KRef, i32) -> i32,
    pub(super) should_play: fn(&Combat, CId, KRef) -> Option<bool>,
    pub(super) should_draw: fn(&mut Combat, bool) -> Option<bool>,
    pub(super) should_reset_energy: fn(&mut Combat, CId) -> Option<bool>,
    pub(super) hp_lost: fn(&mut Combat, usize, CId, i32, CId) -> i32,
    pub(super) should_clear_block: fn(&mut Combat, CId, CId) -> Option<bool>,
    pub(super) should_flush: fn(&mut Combat) -> Option<bool>,
}

const DEFAULT: RelicHooks = RelicHooks {
    damage_percentage_points: 0.0,
    base_room: None,
    initial_enemy: None,
    enemy_death: None,
    after_doom: None,
    after_flush: None,
    after_gold: None,
    hand_emptied: None,
    orb_channeled: None,
    potion_inventory: None,
    modify_x: |_, _, _, value| value,
    prevent_death: |_, _, _| false,
    extra_turn: |_, _| None,
    after_extra_turn: |_, _| {},
    after_hand_draw: |_, _| {},
    power_received: |_, _, _, _, amount, _| amount,
    power_given: |_, _, _, _, amount, _| amount,
    power_given_add: None,
    late_osty_hp_lost: None,
    play_count: |_, _, _, _, count| count,
    after_play_count: |_, _, _, _| {},
    after_preventing_clear: |_, _, _| {},
    hit_count: |_, _, _, n| n,
    arrow: |_, _, _| {},
    observes_skipped_turns: false,
    attributed_exhaust: None,
    mask: Mask::add(&[]),
    gold_gain: None,
    choice: None,
    discard: |_, _| {},
    shuffle: None,
    potion_used: None,
    event: |_, _, _, _, _| {},
    damage_additive: |_, _, _, _, _| 0,
    damage_multiplicative: |_, _, _, _, _, _, _| 1.0,
    block_multiplicative: |_, _, _, _, _| 1.0,
    after_modifying_block: |_, _, _| {},
    hand_draw: |_, _, _, draw, _| draw,
    max_energy: |_, _, _, energy| energy,
    energy_cost: |_, _, _, _, cost, _| cost,
    star_cost: |_, _, _, _, cost| cost,
    should_play: |_, _, _| None,
    should_draw: |_, _| None,
    should_reset_energy: |_, _| None,
    hp_lost: |_, _, _, amount, _| amount,
    should_clear_block: |_, _, _| None,
    should_flush: |_| None,
};
const NO_COMBAT_HOOKS: RelicHooks = RelicHooks { mask: Mask::only(&[]), ..DEFAULT };

macro_rules! catalog {
    (audited { $($id:ident $(: $module:ident)? $(= $preset:expr)?),* $(,)? }
     solo { $($solo:ident $(: $solo_module:ident)? $(= $solo_inline:expr)?),* $(,)? }) => {
        $($(mod $module;)?)*
        $($(mod $solo_module;)?)*
        pub const OWNER_AWARE_RELICS: &[RelicId] = &[$(RelicId::$id,)*];
        static TABLE: [&RelicHooks; RelicId::COUNT] = {
            let mut t = [&DEFAULT; RelicId::COUNT];
            $( $(t[RelicId::$id.index()] = &$module::HOOKS;)?
               $(t[RelicId::$id.index()] = &$preset;)? )*
            $($(t[RelicId::$solo.index()] = &$solo_module::HOOKS;)?
              $(t[RelicId::$solo.index()] = &$solo_inline;)?)*
            t
        };
        static AUDITED: [bool; RelicId::COUNT] = {
            let mut t = [false; RelicId::COUNT];
            $(t[RelicId::$id.index()] = true;)*
            t
        };
    }
}

catalog! {
    audited {
        BurningBlood: burning_blood, HistoryCourse: history_course, ChoicesParadox: choices_paradox,
        Toolbox: toolbox, GamblingChip: gambling_chip, ToastyMittens: toasty_mittens,
        BloodVial: blood_vial, UnceasingTop: unceasing_top,
        // Audited Models/Relics/{Lantern,HappyFlower,Candelabra,Chandelier}.cs:
        // AfterSideTurnStart targets Owner and uses Owner.PlayerCombatState.TurnNumber.
        // VenerableTeaSet.AfterEnergyReset guards player == Owner.
        // SparklingRouge.AfterBlockCleared guards creature == Owner.Creature.
        // ArtOfWar.AfterCardPlayed/AfterSideTurnEnd/AfterEnergyReset track Owner's turns.
        // OrnamentalFan/LetterOpener.AfterCardPlayed count only Owner's cards in progress.
        // Pendulum.BeforeHandDraw/ModifyHandDraw both guard player == Owner.
        Lantern: lantern, LetterOpener: letter_opener, HappyFlower: happy_flower,
        VenerableTeaSet: venerable_tea_set, Chandelier: chandelier, Candelabra: candelabra,
        SparklingRouge: sparkling_rouge, ArtOfWar: art_of_war, OrnamentalFan: ornamental_fan,
        Pendulum: pendulum,
        // Batch 2: audited Models/Relics/<Name>.cs. Each body and modifier below
        // uses Owner.Creature/Owner.PlayerCombatState or guards player/card.Owner.
        // LastingCandy has reward hooks only, not an AfterCombatEnd callback.
        Akabeko: akabeko, MiniatureCannon: miniature_cannon, IceCream: ice_cream,
        LastingCandy: lasting_candy, CloakClasp: cloak_clasp, Nunchaku: nunchaku,
        Pocketwatch: pocketwatch, GamePiece: game_piece, HornCleat: horn_cleat,
        MercuryHourglass: mercury_hourglass,
        // Census group 1: each model audited against Models/Relics/<Name>.cs.
        Anchor: anchor, Kusarigama: kusarigama, Permafrost: permafrost,
        StoneCracker: stone_cracker, Gorget: gorget,
        // Census group 2: audited Models/Relics/<Name>.cs callbacks and modifiers.
        Girya: girya, Shuriken: shuriken, UnsettlingLamp: unsettling_lamp,
        BronzeScales: bronze_scales, OddlySmoothStone: oddly_smooth_stone,
        // Census group 3: audited Models/Relics/<Name>.cs, including card-source
        // ownership for Vambrace and owner inventory for PetrifiedToad.
        RainbowRing: rainbow_ring, Vajra: vajra, PetrifiedToad: petrified_toad,
        RedMask: red_mask, Vambrace: vambrace,
        // Census group 4: Models/Relics/<Name>.cs owner/participant guards.
        Orichalcum: orichalcum, BeatingRemnant: beating_remnant, BagOfMarbles: bag_of_marbles,
        Kunai: kunai, MeatOnTheBone: meat_on_the_bone,
        // Next census group 1: audited Models/Relics/<Name>.cs.
        StrikeDummy: strike_dummy, ParryingShield: parrying_shield, TuningFork: tuning_fork,
        PenNib: pen_nib, CaptainsWheel: captains_wheel,
        // Next census group 2: Models/Relics/<Name>.cs.
        JossPaper: joss_paper, CentennialPuzzle: centennial_puzzle, Bellows: bellows,
        MummifiedHand: mummified_hand, SturdyClamp: sturdy_clamp,
        // BeltBuckle.cs / ReptileTrinket.cs: lifecycle listeners use their own
        // inventory; only ReptileTrinket matches the potion event's owner.
        BeltBuckle: belt_buckle, ReptileTrinket: reptile_trinket,
        // Census group 7: Models/Relics/<Name>.cs; death and post-Osty HP hooks
        // reuse existing dispatch, without changing shared damage.rs death handling.
        GremlinHorn: gremlin_horn, BagOfPreparation: bag_of_preparation, StoneCalendar: stone_calendar,
        TungstenRod: tungsten_rod, RazorTooth: razor_tooth,
        // LizardTail.ShouldDieLate/AfterPreventingDeath: dying Owner only.
        LizardTail: lizard_tail,
        // Models/Relics/{VexingPuzzlebox,RippleBasin,IntimidatingHelmet,RuinedHelmet}.cs.
        VexingPuzzlebox: vexing_puzzlebox, RippleBasin: ripple_basin,
        IntimidatingHelmet: intimidating_helmet, RuinedHelmet: ruined_helmet,
        // Census group 9, Models/Relics/<Name>.cs. PaperPhrog is invoked only by
        // VulnerablePower through the dealer's own player inventory (hooks.rs).
        FestivePopper: festive_popper, CharonsAshes: charons_ashes, RedSkull: red_skull,
        SelfFormingClay: self_forming_clay, PaperPhrog = RelicHooks { damage_percentage_points: 25.0, ..DEFAULT },
        // DemonTongue.cs AfterDamageReceived/BeforeSideTurnStart.
        DemonTongue: demon_tongue,
        // Wide A-M batch 1: Models/Relics/<Name>.cs owner-scoped callbacks.
        DelicateFrond: delicate_frond, BurningSticks: burning_sticks, Byrdpip: byrdpip,
        DivineRight: divine_right, EmberTea: ember_tea,
        // Wide A-M batch 2; FakeAnchor.BeforeCombatStart already uses owner block.
        FakeSneckoEye: fake_snecko_eye, FakeAnchor: fake_anchor, GhostSeed: ghost_seed,
        LavaLamp: lava_lamp, MusicBox: music_box,
        // Wide A-M batch 3: audited Models/Relics/<Name>.cs owner callbacks/modifiers.
        InfusedCore: infused_core, FurCoat: fur_coat, BrilliantScarf: brilliant_scarf,
        BigHat: big_hat, FencingManual: fencing_manual, Bookmark: bookmark,
        DataDisk: data_disk, GoldPlatedCables,
        // N-Z batch b1: audited Models/Relics/<Name>.cs owner-scoped callbacks.
        SlingOfCourage: sling_of_courage, SwordOfJade: sword_of_jade, TeaOfDiscourtesy: tea_of_discourtesy,
        PhilosophersStone: philosophers_stone, ThrowingAxe: throwing_axe,
        // N-Z batch b2: Models/Relics/<Name>.cs owner-scoped callbacks.
        PhylacteryUnbound: phylactery_unbound, OrangeDough: orange_dough, RunicCapacitor: runic_capacitor,
        PaelsLegion: paels_legion, SneckoEye: snecko_eye,
        // N-Z batch b3: Models/Relics/<Name>.cs owner-scoped listeners/modifiers.
        PollinousCore: pollinous_core, VitruvianMinion: vitruvian_minion, VelvetChoker: velvet_choker,
        TwistedFunnel: twisted_funnel, UndyingSigil: undying_sigil, SymbioticVirus: symbiotic_virus,
        Tingsha: tingsha, ToughBandages: tough_bandages,
        // N-Z batch b4: audited Models/Relics/<Name>.cs.
        RingOfTheSnake: ring_of_the_snake, NinjaScroll: ninja_scroll, SneckoSkull: snecko_skull,
        PaperKrane = RelicHooks { damage_percentage_points: -15.0, ..DEFAULT }, Regalite: regalite, PowerCell: power_cell,
        NutritiousOyster = NO_COMBAT_HOOKS, Sai: sai,
        // N-Z batch b5: six acquisition-only models plus owner draw/autoplay.
        PrecariousShears = NO_COMBAT_HOOKS, PaelsGrowth = NO_COMBAT_HOOKS, Whetstone = NO_COMBAT_HOOKS,
        PandorasBox = NO_COMBAT_HOOKS, NeowsTalisman = NO_COMBAT_HOOKS, PotionBelt = NO_COMBAT_HOOKS,
        RingOfTheDrake: ring_of_the_drake, WhisperingEarring: whispering_earring,
        // N-Z batch b6: Models/Relics/<Name>.cs; acquisition/rest hooks never
        // execute in combat. Energy and cost callbacks guard the owner.
        PrismaticGem: prismatic_gem, Pantograph: pantograph, Shovel = NO_COMBAT_HOOKS,
        SpikedGauntlets: spiked_gauntlets, VeryHotCocoa: very_hot_cocoa, SignetRing = NO_COMBAT_HOOKS,
        WongosMysteryTicket: wongos_mystery_ticket, SeaGlass = NO_COMBAT_HOOKS,
        // N-Z batch b7: Models/Relics/<Name>.cs owner deck/shuffle/turn/pickup audit.
        RegalPillow = NO_COMBAT_HOOKS, WingCharm = NO_COMBAT_HOOKS, PaelsClaw = NO_COMBAT_HOOKS,
        ToyBox: toy_box, TheAbacus: the_abacus, RingingTriangle: ringing_triangle,
        WarHammer: war_hammer, TriBoomerang = NO_COMBAT_HOOKS,
        // N-Z batch b8: Models/Relics/<Name>.cs; only TheBoot acts in combat.
        WongoCustomerAppreciationBadge = NO_COMBAT_HOOKS, TouchOfOrobas = NO_COMBAT_HOOKS,
        NewLeaf = NO_COMBAT_HOOKS, WhiteBeastStatue = NO_COMBAT_HOOKS, TheCourier = NO_COMBAT_HOOKS,
        SilverCrucible = NO_COMBAT_HOOKS, SmallCapsule = NO_COMBAT_HOOKS, TheBoot: the_boot,
        // N-Z batch b9: pickup/deck-only models, and PumpkinCandle's owner energy.
        NeowsSacrifice = NO_COMBAT_HOOKS, Strawberry = NO_COMBAT_HOOKS, PumpkinCandle: pumpkin_candle,
        PunchDagger = NO_COMBAT_HOOKS, ToxicEgg = NO_COMBAT_HOOKS, SereTalon = NO_COMBAT_HOOKS,
        TanxsWhistle = NO_COMBAT_HOOKS, NeowsTorment = NO_COMBAT_HOOKS,
        // N-R batch b10: Models/Relics/PaelsTears.cs:38,48,57;
        // PaelsBlood.cs:14 / RunicPyramid.cs:10 guard player == Owner.
        // Other models have acquisition/reward/room hooks only (hooks.rs).
        PaelsTears: paels_tears, PaelsBlood: paels_blood, PhialHolster = NO_COMBAT_HOOKS,
        RoyalStamp = NO_COMBAT_HOOKS, PaelsWing = NO_COMBAT_HOOKS, Planisphere = NO_COMBAT_HOOKS,
        RunicPyramid: runic_pyramid, OldCoin = NO_COMBAT_HOOKS,
        // N-R b11, census rank: Models/Relics/<Name>.cs. Six models affect
        // acquisition/rewards only; PaelsFlesh/RoyalPoison use Owner.TurnNumber.
        PrayerWheel = NO_COMBAT_HOOKS, Orrery = NO_COMBAT_HOOKS, Pear = NO_COMBAT_HOOKS, PreciseScissors = NO_COMBAT_HOOKS,
        PaelsFlesh: paels_flesh, PaelsHorn = NO_COMBAT_HOOKS, PreservedFog = NO_COMBAT_HOOKS, RoyalPoison: royal_poison,
        // N-R b12: Models/Relics/Pomander.cs:17 / NutritiousSoup.cs:21 /
        // NeowsBones.cs:38 only acquire deck/reward effects. RadiantPearl.cs:32
        // creates Luminesce only for the starting Owner.
        Pomander = NO_COMBAT_HOOKS, NutritiousSoup = NO_COMBAT_HOOKS, NeowsBones = NO_COMBAT_HOOKS, RadiantPearl: radiant_pearl,
        // Models/Relics/PaelsTooth.cs:93: living Owner, owner's stored cards and rewards RNG.
        PaelsTooth: paels_tooth,
        PaelsEye: paels_eye,
        // H-M batch h1: Models/Relics/<Name>.cs. Four run-layer-only relics
        // have no combat callbacks; MawBank has a pre-room snapshot adapter.
        Metronome: metronome, LunarPastry: lunar_pastry, HelicalDart: helical_dart,
        IronClub: iron_club, HeftyTablet, LoomingFruit,
        MealTicket, MawBank: maw_bank,
        // Wide A-M batch 4: Models/Relics/<Name>.cs owner and participant guards.
        FakeOrichalcum: fake_orichalcum, FuneraryMask: funerary_mask, GalacticDust: galactic_dust,
        BoundPhylactery: bound_phylactery, IvoryTile: ivory_tile, MiniRegent: mini_regent,
        BoneFlute: bone_flute, CrackedCore: cracked_core,
        // H-M h2: Kifuda/LeadPaperweight/LeesWaffle.AfterObtained only;
        // MoltenEgg modifies rewards, shop results and permanent-deck additions.
        // None has a combat callback, owner turn counter, combat RNG or saved state.
        // Acquisition results belong to the supplied per-owner entry snapshot.
        Kifuda, LeadPaperweight, MoltenEgg, LeesWaffle,
        // H-M h3, Models/Relics/<Name>.cs. Acquisition/reward/map/rest
        // callbacks are not combat effects; pickup paths remain owner-fail-closed.
        HandDrill: hand_drill, MiniatureTent, JewelryBox,
        MysticLighter: mystic_lighter, LostCoffer, Kaleidoscope,
        JuzuBracelet, LavaRock,
        // A-G batch 5: DreamCatcher / DeprecatedRelic have no combat callbacks;
        // BloodSoakedRose's equipped modifier already guards the queried Owner.
        EmotionChip: emotion_chip, DreamCatcher, Crossbow: crossbow,
        DeprecatedRelic, FakeHappyFlower: fake_happy_flower, BloodSoakedRose: blood_soaked_rose,
        DragonFruit: dragon_fruit, FishingRod: fishing_rod,
        // A-G equipped batch 6, Models/Relics/<Name>.cs: BlackBlood heals Owner.
        // Others affect acquisition/map/deck/rewards only. Combat snapshot loaders
        // must preserve their already-applied effects; do not synthesize pickups.
        ArchaicTooth, FresnelLens, EmptyCage,
        GoldenCompass, DarkstonePeriapt, BlackBlood: black_blood,
        DistinguishedCape, FakeMango,
        // H-M h4, Models/Relics/<Name>.cs. Only MrStruggles has a combat
        // callback; the other seven act on shop/rest/deck/acquisition state.
        MembershipCard, MrStruggles: mr_struggles, LargeCapsule,
        LordsParasol, MeatCleaver, Mango,
        LuckyFysh, MassiveScroll,
        // A-G batch 7, Models/Relics/<Name>.cs: GnarledHammer/BeautifulBracelet/
        // Claws are pickup-only; FakeMerchantsRug has no overrides. Preserve the
        // supplied deck/enchantments; never synthesize acquisition in combat.
        GnarledHammer, DaughterOfTheWind: daughter_of_the_wind,
        FakeMerchantsRug, FakeStrikeDummy: fake_strike_dummy,
        BeautifulBracelet, BigMushroom: big_mushroom, Claws,
        FakeBloodVial: fake_blood_vial,
        // H-M h5: LostWisp.AfterCardPlayed and JeweledMask.BeforeHandDraw
        // use Owner; LeafyPoultice.AfterObtained has no combat callback.
        LostWisp: lost_wisp, JeweledMask: jeweled_mask, LeafyPoultice,
        // A-G batch 8, Models/Relics/<Name>.cs. BlessedAntler and BowlerHat have
        // owner-scoped combat paths; the other six affect pickup/deck/rewards only.
        // Snapshot admission never synthesizes those run-layer lifecycle effects.
        CallingBell, FragrantMushroom, BlessedAntler: blessed_antler,
        BowlerHat: bowler_hat, Circlet, BingBong,
        BookOfFiveRings, AmethystAubergine,
        // MP run acquisition applies these AfterObtained effects before entry.
        // CursedPearl, GoldenPearl and StoneHumidifier are also admitted below.
        LeadPaperweight, NeowsTorment, SmallCapsule,
        // A-G batch 9: Models/Relics/<Name>.cs. Six affect only acquisition/rewards;
        // equipped snapshots preserve those effects without replaying pickup.
        ArcaneScroll, DowsingRod, AlchemicalCoffer,
        DollysMirror, Cauldron, DivineDestiny: divine_destiny,
        BlackStar, BoomingConch: booming_conch,
        // A-G batch 10, Models/Relics/<Name>.cs: GlassEye/Glitter/Driftwood and
        // EternalFeather have acquisition/reward/rest hooks only. Supplied equipped
        // snapshots preserve those run effects; the other four use Owner guards.
        GlassEye, Glitter, Driftwood, Ectoplasm: ectoplasm,
        FakeVenerableTeaSet: fake_venerable_tea_set, Fiddle: fiddle, ChemicalX: chemical_x,
        EternalFeather,
        // D-G batch 11, Models/Relics/<Name>.cs. DiamondDiadem/ForgottenSoul use
        // Owner combat callbacks; six other models affect acquisition/deck/rewards.
        FakeLeesWaffle, DiamondDiadem: diamond_diadem, ForgottenSoul: forgotten_soul,
        FrozenEgg, ElectricShrymp, DingyRug,
        DustyTome, GoldenPearl,
        // A-C c1: audited Models/Relics/<Name>.cs; pickup-only models
        // preserve supplied entry state and reject legacy teammate acquisition.
        BoneTea: bone_tea, Astrolabe, Bread: bread, ChosenCheese: chosen_cheese,
        BiiigHug: biiig_hug, CursedPearl, BookRepairKnife: book_repair_knife, Brimstone: brimstone,
        // S-Z s1, Models/Relics/<Name>.cs: TinyMailbox:14-23 and
        // StoneHumidifier:18-24 guard Owner's rest heal. SilkenTress:47-82 is a
        // one-use owner reward modifier. ScrollBoxes:32-43, WarPaint:20-28 and
        // YummyCookie:69-77 are pickup-only; supplied snapshots already include them.
        // SealOfGold:25-32 spends Owner.Gold; SwordOfStone:40-50 counts elite wins.
        TinyMailbox, SealOfGold: seal_of_gold, SilkenTress,
        ScrollBoxes, WarPaint, YummyCookie,
        SwordOfStone: sword_of_stone, StoneHumidifier,
        // S-Z s2, Models/Relics/<Name>.cs: Sozu:17-29 guards the queried Owner;
        // WingedBoots:31-100 affects travel only; WhiteStar:19-30 affects Owner's
        // elite rewards only. SandCastle:22-31 / Storybook:17-21 are pickup-only.
        // ScreamingFlagon:21-27 checks the participating Owner's empty hand.
        Sozu: sozu, WingedBoots, ScreamingFlagon: screaming_flagon,
        WhiteStar, SandCastle, Storybook,
        // 0.113.0 event relics act on relic.owner only.
        BathRobes: bath_robes, BathTowel: bath_towel, Byrdine: byrdine, MightyWings: mighty_wings,
        ObsidianVice: obsidian_vice, Thumbscrew: thumbscrew, TormentousCollar: tormentous_collar, Wuppy: wuppy,
        // 0.113.0 Fool relics: every callback reads relic.owner.
        SongBow: song_bow, Storyteller: storyteller, ConductorsBaton: conductors_baton, ExerciseMat: exercise_mat,
        Fertilizer: fertilizer, BizarreLamp: bizarre_lamp, Ocarina: ocarina, Twine: twine, WhittlingKnife: whittling_knife,
    }
    solo { PureWater: pure_water }
}

pub(crate) use wuppy::initialize_wuppy;

#[inline]
pub(super) fn get(id: RelicId) -> &'static RelicHooks { TABLE[id.index()] }

#[inline]
pub(super) fn owner_aware(id: RelicId) -> bool { AUDITED[id.index()] }

static MASKS: [u128; RelicId::COUNT] = {
    let mut masks = [0; RelicId::COUNT];
    let mut i = 0;
    while i < masks.len() {
        let mask = TABLE[i].mask;
        masks[i] = (RELIC_INFO[i].hook_mask & mask.keep) | mask.add;
        i += 1;
    }
    masks
};

#[inline]
pub(crate) fn relic_hook_mask(id: RelicId) -> u128 { MASKS[id.index()] }
