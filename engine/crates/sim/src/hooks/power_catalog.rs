//! A callback acts on one already-selected power instance. The typed lookup must never
//! be iterated to build listener lists: application order is combat state, not metadata.
//! A `powers!` row can name an item module or supply `Id = PowerHooks { ..DEFAULT }` inline.
use super::*;

mod families;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Untargeted {
    Missing,
    Neutral,
    Query,
}

#[derive(Clone, Copy)]
pub(super) struct PowerHooks {
    pub(super) allows_play: fn(&Combat, PRef, CId, KRef) -> bool,
    pub(super) internal_power: Option<PowerId>,
    pub(super) fool: bool,
    pub(super) auto_post_play: bool,
    pub(super) force_turn_end: bool,
    pub(super) owner_hand_draw_only: bool,
    pub(super) neutral_untargeted_cap: bool,
    pub(super) untargeted_mul: Untargeted,
    pub(super) untargeted_add: Option<fn(&mut Combat, PRef, CId, CId, KRef) -> i32>,
    pub(super) fool_event: Option<fn(&mut Combat, PRef, CId, Hook, Ev) -> bool>,
    pub(super) before_applied: Option<fn(&mut Combat, PowerId, CId, i32, CId, Option<KRef>) -> bool>,
    pub(super) after_applied: Option<fn(&mut Combat, PRef) -> bool>,
    pub(super) after_card_generated: Option<fn(&mut Combat, PRef, CId, KRef, Option<CId>)>,
    pub(super) after_real_block_query: Option<fn(&mut Combat, PRef, Props, Option<KRef>, i32)>,
    pub(super) after_modifying_block: Option<fn(&mut Combat, PRef, CId)>,
    pub(super) after_attack: Option<fn(&mut Combat, PRef, CId, Option<CId>, Option<CId>, Props, Option<KRef>)>,
    pub(super) after_block_cleared: Option<fn(&mut Combat, PRef, CId, CId)>,
    pub(super) after_block_gained: Option<fn(&mut Combat, PRef, CId, CId, i32)>,
    pub(super) after_card_entered_combat: Option<fn(&mut Combat, PRef, CId, KRef)>,
    pub(super) after_card_exhausted: Option<fn(&mut Combat, PRef, CId, KRef, bool)>,
    pub(super) after_card_played: Option<fn(&mut Combat, PRef, CId, KRef)>,
    pub(super) after_combat_end: Option<fn(&mut Combat, PRef, CId)>,
    pub(super) after_damage_given: Option<fn(&mut Combat, PRef, CId, CId, Option<CId>, i32, i32, Props)>,
    pub(super) after_damage_received: Option<fn(&mut Combat, PRef, CId, CId, Option<CId>, i32, i32, Props)>,
    pub(super) after_energy_reset: Option<fn(&mut Combat, PRef, CId, CId)>,
    pub(super) after_modifying_card_play_count: Option<fn(&mut Combat, PRef, CId, KRef)>,
    pub(super) after_modifying_card_play_result: Option<fn(&mut Combat, PRef, CId)>,
    pub(super) after_player_turn_start: Option<fn(&mut Combat, PRef, CId, CId)>,
    pub(super) after_power_amount_changed: Option<fn(&mut Combat, PRef, CId, CId, PowerId, i32, Option<CId>, Option<KRef>)>,
    pub(super) after_side_turn_start: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) after_turn_end: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) after_turn_end_late: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) auto_pre_play: Option<fn(&mut Combat, PRef, CId, Ev)>,
    pub(super) before_attack: Option<fn(&mut Combat, PRef, CId, Option<CId>, Props, Option<KRef>)>,
    pub(super) before_card_played: Option<fn(&mut Combat, PRef, CId, KRef)>,
    pub(super) before_combat_start: Option<fn(&mut Combat, PRef)>,
    pub(super) before_damage_received: Option<fn(&mut Combat, PRef, CId, CId, Option<CId>, Props)>,
    pub(super) before_hand_draw: Option<fn(&mut Combat, PRef, CId, CId)>,
    pub(super) before_potion_used: Option<fn(&mut Combat, PRef, CId)>,
    pub(super) before_side_turn_start: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) before_turn_end: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) before_turn_end_early: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) before_turn_end_very_early: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) block_additive: Option<fn(&Combat, PRef, CId, CId, Props, Option<KRef>, i32, &mut Option<&'static str>) -> i32>,
    pub(super) block_multiplicative: Option<fn(&Combat, PRef, CId, CId, Props, Option<KRef>, &mut Option<&'static str>) -> f64>,
    pub(super) card_cost: Option<fn(&Combat, PRef, CId, KRef, i32, bool) -> Option<i32>>,
    pub(super) character_after_turn_end: Option<fn(&mut Combat, PRef, CId, Side)>,
    pub(super) character_modify_hand_draw: Option<fn(&mut Combat, PRef, i32) -> Option<i32>>,
    pub(super) character_should_clear_block: Option<fn(&mut Combat, PRef, CId, CId) -> Option<bool>>,
    pub(super) clear_block: Option<fn(CId, CId) -> bool>,
    pub(super) damage_additive: Option<fn(&Combat, PRef, CId, Option<CId>, Option<CId>, Props, Option<KRef>, bool, &mut Option<&'static str>) -> i32>,
    pub(super) damage_cap: Option<fn(&Combat, PRef, CId, Option<CId>, Option<CId>, &mut Option<&'static str>) -> f64>,
    pub(super) damage_multiplicative: Option<fn(&Combat, PRef, CId, Option<CId>, Option<CId>, Props, Option<KRef>, &mut Option<&'static str>) -> f64>,
    pub(super) hand_draw: Option<fn(&Combat, PRef, i32) -> (i32, bool)>,
    pub(super) hp_changed: Option<fn(&mut Combat, PRef, CId, CId, i32)>,
    pub(super) hp_lost: Option<fn(&mut Combat, PRef, CId, CId, Hook, i32, Option<KRef>) -> i32>,
    pub(super) max_energy: Option<fn(&Combat, PRef, i32) -> i32>,
    pub(super) modify_card_play_count: Option<fn(&mut Combat, PRef, CId, KRef, i32) -> i32>,
    pub(super) modify_card_play_result: Option<fn(&mut Combat, PRef, CId, KRef, i32, PileKind, PilePos) -> (PileKind, PilePos)>,
    pub(super) on_card_drawn: Option<fn(&mut Combat, PRef, CId, KRef)>,
    pub(super) on_removed: Option<fn(&mut Combat, PRef, CId)>,
    pub(super) should_draw: Option<fn(bool) -> bool>,
    pub(super) should_flush: Option<fn(CId, CId) -> bool>,
    pub(super) tick_enemy_side: Option<fn(&mut Combat, PRef)>,
}

const DEFAULT: PowerHooks = PowerHooks {
    allows_play: |_, _, _, _| true,
    internal_power: None,
    fool: false,
    auto_post_play: false,
    force_turn_end: false,
    owner_hand_draw_only: false,
    neutral_untargeted_cap: false,
    untargeted_mul: Untargeted::Missing,
    untargeted_add: None,
    fool_event: None,
    before_applied: None,
    after_applied: None,
    after_card_generated: None,
    after_real_block_query: None,
    after_modifying_block: None,
    after_attack: None,
    after_block_cleared: None,
    after_block_gained: None,
    after_card_entered_combat: None,
    after_card_exhausted: None,
    after_card_played: None,
    after_combat_end: None,
    after_damage_given: None,
    after_damage_received: None,
    after_energy_reset: None,
    after_modifying_card_play_count: None,
    after_modifying_card_play_result: None,
    after_player_turn_start: None,
    after_power_amount_changed: None,
    after_side_turn_start: None,
    after_turn_end: None,
    after_turn_end_late: None,
    auto_pre_play: None,
    before_attack: None,
    before_card_played: None,
    before_combat_start: None,
    before_damage_received: None,
    before_hand_draw: None,
    before_potion_used: None,
    before_side_turn_start: None,
    before_turn_end: None,
    before_turn_end_early: None,
    before_turn_end_very_early: None,
    block_additive: None,
    block_multiplicative: None,
    card_cost: None,
    character_after_turn_end: None,
    character_modify_hand_draw: None,
    character_should_clear_block: None,
    clear_block: None,
    damage_additive: None,
    damage_cap: None,
    damage_multiplicative: None,
    hand_draw: None,
    hp_changed: None,
    hp_lost: None,
    max_energy: None,
    modify_card_play_count: None,
    modify_card_play_result: None,
    on_card_drawn: None,
    on_removed: None,
    should_draw: None,
    should_flush: None,
    tick_enemy_side: None,
};

macro_rules! powers {
    ($($id:ident $(: $module:ident)? $(= $inline:expr)?),* $(,)?) => {
        $($(mod $module;)?)*
        static TABLE: [&PowerHooks; PowerId::COUNT] = {
            let mut table = [&DEFAULT; PowerId::COUNT];
            $($(table[PowerId::$id.index()] = &$module::HOOKS;)?
              $(table[PowerId::$id.index()] = &$inline;)?)*
            table
        };
    };
}

const FOOL: PowerHooks = PowerHooks { fool: true, ..DEFAULT };
const OWNER_HAND_DRAW: PowerHooks = PowerHooks { owner_hand_draw_only: true, ..DEFAULT };
const FOCUS: PowerHooks = PowerHooks { internal_power: Some(PowerId::Focus), ..DEFAULT };
const TEMP_STRENGTH: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Strength),
    character_after_turn_end: Some(families::temporary_strength_end),
    after_power_amount_changed: Some(families::temporary_strength_change),
    ..DEFAULT
};

fn query_untargeted_add(combat: &mut Combat, p: PRef, owner: CId, dealer: CId, card: KRef) -> i32 {
    let mut fault = None;
    let amount = combat.power_damage_additive(p, owner, Some(dealer), Some(PLAYER), Props::MOVE,
        Some(card), false, &mut fault);
    if let Some(reason) = fault { combat.unported(reason); }
    amount
}

powers! {
    ChainsOfBinding: chains_of_binding, Ringing: ringing, Sloth: sloth, Smoggy: smoggy,
    // These families use the combat commands implemented by the specialist modules.
    CreativeAi: creative_ai, SpectrumShift: spectrum_shift, ForegoneConclusion: foregone_conclusion,
    Coordinate = TEMP_STRENGTH, CrushUnder = TEMP_STRENGTH, DarkShackles = TEMP_STRENGTH,
    DyingStar = TEMP_STRENGTH, EnfeeblingTouch = TEMP_STRENGTH, Mangle = TEMP_STRENGTH,
    MonarchsGazeStrengthDown = TEMP_STRENGTH, PiercingWail = TEMP_STRENGTH,
    ReptileTrinket = TEMP_STRENGTH, ShacklingPotion = TEMP_STRENGTH,
    TemporaryStrength = PowerHooks { internal_power: Some(PowerId::Strength), ..DEFAULT },
    TemporaryFocus = FOCUS, FocusedStrike = FOCUS, Hotfix = FOCUS, HyperbeamFocusDown = FOCUS, Synchronize = FOCUS,
    Aim = FOOL, AllIsWell = FOOL, Amnesia = FOOL, Archery = FOOL,
    ChoBarbs = PowerHooks { before_applied: Some(crate::fool::powers::before_thorns_applied), ..FOOL },
    Compost = FOOL, ConductorsBaton = FOOL, CoveringFire = FOOL, DislikeYou = FOOL, Ecstasy = FOOL,
    Encore = PowerHooks { after_applied: Some(crate::fool::powers::after_applied), ..FOOL },
    Ennui = FOOL, Ensemble = FOOL, ExplosiveArrows = FOOL, HiddenRoots = FOOL, Honing = FOOL,
    Impaled = PowerHooks { fool_event: Some(|c, p, owner, hook, ev| {
        let (Hook::AfterDamageReceived, Ev::Damage { target, dealer, card_source, props, .. }) = (hook, ev) else { return false; };
        if target == owner && let Some(applier) = c.powers[p as usize].applier {
            c.fool_impaled_damage(applier, target, dealer, props, card_source);
        }
        true
    }), ..FOOL },
    KiVerse = FOOL, LostLute = FOOL,
    Lullaby = PowerHooks { after_applied: Some(crate::fool::powers::after_applied), ..FOOL },
    Motif = FOOL, MythicForm = FOOL, Quietus = FOOL, SerratedArrows = FOOL, ShowOff = FOOL,
    Simpleton = PowerHooks { auto_post_play: true, fool_event: Some(|c, p, owner, hook, ev| {
        let (Hook::BeforeTurnEnd, Ev::Side(side)) = (hook, ev) else { return false; };
        side != c.cr(owner).side || crate::fool::powers::after_auto_post_play(c, p, owner)
    }), ..FOOL },
    SongPath = FOOL, Stretch: stretch, Tune = FOOL, ViolentChord = FOOL, Yah = FOOL,
    Conqueror: conqueror, OneForAll: one_for_all,
    Accuracy: accuracy,
    AeonglassDominion: dread,
    Afterimage: afterimage,
    Aggression: aggression,
    Anticipate: anticipate,
    Asleep: asleep,
    Automation: automation,
    Barricade: barricade,
    BattlewornDummyTimeLimit: battleworn_dummy_time_limit,
    BeaconOfHope: beacon_of_hope,
    BlockNextTurn: block_next_turn,
    Blur: blur,
    BorrowedTime: borrowed_time,
    Buffer: buffer,
    Burrowed: burrowed,
    Burst: burst,
    Cacophony: cacophony,
    Calamity: calamity,
    Calcify: calcify,
    CallOfTheVoid: call_of_the_void,
    Clarity: clarity,
    Colossus: colossus,
    Concoct: concoct,
    Confused: confused,
    Constrict: constrict,
    CorrosiveWave: corrosive_wave,
    Corruption: corruption,
    Countdown: countdown,
    Covered: covered,
    CrimsonMantle: crimson_mantle,
    Curious: curious,
    CurlUp: curl_up,
    Dampen: dampen,
    DanseMacabre: danse_macabre,
    DarkEmbrace: dark_embrace,
    Debilitate: debilitate,
    Demesne: demesne,
    Demise: demise,
    DemonForm: demon_form,
    DevourLife: devour_life,
    Dexterity: dexterity,
    Disintegration: disintegration,
    Doom: doom,
    DoubleDamage: double_damage,
    DrawCardsNextTurn: draw_cards_next_turn,
    Duplication: duplication,
    EnergyNextTurn: energy_next_turn,
    Enrage: enrage,
    Entropy: entropy,
    Envenom: envenom,
    EscapeArtist: escape_artist,
    Fade: fade,
    Fasten: fasten,
    FeedingFrenzy: feeding_frenzy,
    FeelNoPain: feel_no_pain,
    Feral: feral,
    FlameBarrier: flame_barrier,
    Flanking: flanking,
    FlexPotion: flex_potion,
    Flutter: flutter,
    ForbiddenGrimoire: forbidden_grimoire,
    Frail: frail,
    FreeAttack: free_attack,
    FreePower: free_power,
    FreeSkill: free_skill,
    Friendship: friendship,
    Galvanic: galvanic,
    Gigantification: gigantification,
    GodByrd: god_byrd,
    Grapple: grapple,
    Guarded: guarded,
    Hang: hang,
    HardToKill: hard_to_kill,
    HardenedShell: hardened_shell,
    Hatch: hatch,
    Haunt: haunt,
    HelicalDart: helical_dart,
    HelloWorld: hello_world,
    Hellraiser: hellraiser,
    Hex: hex,
    HighVoltage: high_voltage,
    Illusion: illusion,
    Imbalanced: imbalanced,
    ImitationLearning: imitation_learning,
    Improvement: improvement,
    Inferno: inferno,
    InsatiableDominion = dread::HOOKS,
    InfiniteBlades: infinite_blades,
    Intangible: intangible,
    Intercept: intercept,
    Juggernaut: juggernaut,
    Juggling: juggling,
    Knockdown: knockdown,
    LagavulinMatriarchDominion = dread::HOOKS,
    Lethality: lethality,
    MagicBomb: magic_bomb,
    MasterPlanner: master_planner,
    Mayhem: mayhem,
    MindRot: mind_rot,
    MonarchsGaze: monarchs_gaze,
    Monologue: monologue,
    NecroMastery: necro_mastery,
    Nemesis: nemesis,
    Neurosurge: neurosurge,
    Nightmare: nightmare,
    NoBlock: no_block,
    NoDraw: no_draw,
    Nostalgia: nostalgia,
    NoxiousFumes: noxious_fumes,
    Oblivion: oblivion,
    OneTwoPunch: one_two_punch,
    Orbit: orbit,
    Pagestorm: pagestorm,
    PainfulStabs: painful_stabs,
    Panache: panache,
    PaperCuts: paper_cuts,
    PersonalHive: personal_hive,
    PhantomBlades: phantom_blades,
    Plating: plating,
    Plow: plow,
    Poison: poison,
    PossessSpeed: possess_speed,
    PossessStrength: possess_strength,
    PrepTime: prep_time,
    Pyre: pyre,
    Radiance: radiance,
    Rage: rage,
    Rampart: rampart,
    ReaperForm: reaper_form,
    Rebound: rebound,
    Reflect: reflect,
    Regen: regen,
    RetainHand: retain_hand,
    Ritual: ritual,
    RollingBoulder: rolling_boulder,
    Royalties: royalties,
    Rupture: rupture,
    Sandpit: sandpit,
    SelfFormingClay: self_forming_clay,
    SentryMode: sentry_mode,
    SerpentForm: serpent_form,
    SetupStrike: setup_strike,
    ShadowStep: shadow_step,
    Shadowmeld: shadowmeld,
    Shriek: shriek,
    Shrink: shrink,
    Shroud: shroud,
    SicEm: sic_em,
    Skittish: skittish,
    SleightOfFlesh: sleight_of_flesh,
    Slippery: slippery,
    Slow: slow,
    Slumber: slumber,
    Sneaky: sneaky,
    Soar: soar,
    Soulbound: soulbound,
    SpeedPotion: speed_potion,
    Speedster: speedster,
    SpiritOfAsh: spirit_of_ash,
    Stampede: stampede,
    Strangle: strangle,
    Strength: strength,
    Suck: suck,
    SummonNextTurn: summon_next_turn,
    Surrounded: surrounded,
    TagTeam: tag_team,
    Tainted: tainted,
    Tangled: tangled,
    Tank: tank,
    TemporaryDexterity: temporary_dexterity,
    Tender: tender,
    Territorial: territorial,
    TheBomb: the_bomb,
    TheGambit: the_gambit,
    Thorns: thorns,
    ToolsOfTheTrade: tools_of_the_trade,
    ToricToughness: toric_toughness,
    Tracking: tracking,
    Tyranny: tyranny,
    Underworld: underworld,
    Unmovable: unmovable,
    Veilpiercer: veilpiercer,
    Vicious: vicious,
    Vigor: vigor,
    VitalSpark: vital_spark,
    VoidForm: void_form,
    Vulnerable: vulnerable,
    WasteAway: waste_away,
    Weak: weak,
    WellLaidPlans: well_laid_plans,
    WitheringPresence: withering_presence,
    WraithForm: wraith_form,
    YouAreMine = dread::HOOKS,
    Explosive = dread::HOOKS,
}

#[inline]
pub(super) fn get(id: PowerId) -> &'static PowerHooks { TABLE[id.index()] }

impl Combat {
    /// InternallyAppliedPower of the audited temporary Strength/Dexterity/Focus families.
    pub fn relic_temporary_internal_power(id: PowerId) -> Option<PowerId> {
        get(id).internal_power
    }

    #[inline]
    fn pw_amount(&self, p: PRef) -> i32 {
        self.powers[p as usize].amount
    }

    /// `dealer is owner or dealer.pet_owner is owner`.
    #[inline]
    fn dealt_by_owner_or_pet(&self, owner: CId, dealer: Option<CId>) -> bool {
        dealer.is_some_and(|d| d == owner || self.cr(d).pet_owner == Some(owner))
    }

    /// r7 `_amounts_for_played_cards[id(card)] = amount` (dict keyed by card identity).
    fn power_card_amount_set(&mut self, owner: CId, id: PowerId, k: KRef, amount: i32) {
        if let Some(e) = self.power_card_amounts.iter_mut().find(|e| e.0 == owner && e.1 == id && e.2 == k) {
            e.3 = amount;
        } else {
            self.power_card_amounts.push((owner, id, k, amount));
        }
    }

    /// r7 `_amounts_for_played_cards.pop(id(card), 0)`.
    fn power_card_amount_take(&mut self, owner: CId, id: PowerId, k: KRef) -> i32 {
        match self.power_card_amounts.iter().position(|e| e.0 == owner && e.1 == id && e.2 == k) {
            Some(i) => self.power_card_amounts.remove(i).3,
            None => 0,
        }
    }
}
