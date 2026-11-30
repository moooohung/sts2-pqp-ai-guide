//! r7 `cards/base.py` `CardInstance`, as a compact `Copy`-free struct living in a combat arena.

use crate::tables::*;
use arrayvec::ArrayVec;

#[path = "enchant.rs"]
pub(crate) mod enchant;

/// Index of a creature in `Combat::creatures`.
pub type CId = u8;
/// Index of a card in `Combat::cards`.
pub type KRef = u16;

/// r7 CardInstance's single combat affliction slot. The current native corpus uses these
/// four names; only one may be present on a card at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAffliction {
    Bound,
    Smog,
    Entangled,
    Galvanized,
    Hexed,
    Ringing,
    Tainted,
}

impl CardAffliction {
    /// ModelId.Entry of the Affliction model (PascalCase class name, slugified).
    pub fn model_name(self) -> &'static str {
        match self {
            Self::Bound => "Bound", Self::Smog => "Smog", Self::Entangled => "Entangled",
            Self::Galvanized => "Galvanized", Self::Hexed => "Hexed", Self::Ringing => "Ringing",
            Self::Tainted => "Tainted",
        }
    }
}

/// ModelId.Compare (0.113.0): null first, then ordinal Entry. `a`/`b` are model class
/// names; the Entry is their SCREAMING_SNAKE slug (`TezcatarasEmber` -> `TEZCATARAS_EMBER`).
fn model_id_cmp(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    fn slug(name: &str) -> impl Iterator<Item = char> + '_ {
        name.chars().enumerate().flat_map(|(i, c)| {
            let sep = (i > 0 && c.is_ascii_uppercase()).then_some('_');
            sep.into_iter().chain(std::iter::once(c.to_ascii_uppercase()))
        })
    }
    match (a, b) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(a), Some(b)) => slug(a).cmp(slug(b)),
    }
}

/// Effect vars per card: the r7 maximum is 12 (MAD_SCIENCE); build.rs asserts the table fits.
pub const MAX_CARD_VARS: usize = 12;

/// Audited enchantment definition order; the generated EnchantmentId uses these ordinals.
pub const ENCHANTMENT_NAMES: &[&str] = &[
    // Models/Enchantments/Clone.cs is an empty EnchantmentModel subclass: no combat
    // hook overrides. Its marker is consumed by CloneRestSiteOption, not combat.
    "Adroit", "Clone", "Corrupted", "Favored", "Glam", "Goopy", "Imbued", "Inky", "Instinct", "Momentum",
    "Nimble", "PerfectFit", "RoyallyApproved", "Sharp", "Slither", "SlumberingEssence", "SoulsPower",
    "Sown", "Spiral", "Steady", "Swift", "TezcatarasEmber", "Vigorous",
];
pub const ENCHANT_SHARP: &str = "Sharp";
/// Enchantments whose every r7 effect is ported.
pub const PORTED_ENCHANTMENTS: &[&str] = ENCHANTMENT_NAMES;

/// Card-level hooks that never act inside a combat (run layer only).
pub const RUN_ONLY_CARD_HOOKS: u32 = (1 << CardHook::NextEventHooks as u32)
    | (1 << CardHook::UnknownRoomTypesHooks as u32)
    | (1 << CardHook::BeforeRoomEnteredHooks as u32)
    | (1 << CardHook::GeneratedMapHooks as u32)
    | (1 << CardHook::GeneratedMapLateHooks as u32)
    | (1 << CardHook::AfterMapGeneratedHooks as u32)
    | (1 << CardHook::QuestCompleteHooks as u32)
    | (1 << CardHook::RestSiteOptionsHooks as u32)
    // run: cards/status.py:1710
    | (1 << CardHook::AfterCombatEndHooks as u32);
/// Card-level hooks ported for this card (the engine calls them; see content `card_hook_*`).
pub const fn wired_card_hooks(id: CardId) -> u32 {
    match id {
        CardId::Melancholy => 1 << CardHook::AfterDeathHooks as u32,
        CardId::RightHandHand => 1 << CardHook::LateEffects as u32,
        CardId::Flatten => (1 << CardHook::AfterAttackHooks as u32)
            | (1 << CardHook::AfterCardEnteredCombatHooks as u32),
        CardId::HighFive => 1 << CardHook::PlayabilityHooks as u32,
        CardId::BansheesCry => (1 << CardHook::AfterCardPlayedHooks as u32)
            | (1 << CardHook::AfterCardEnteredCombatHooks as u32),
        CardId::Burn | CardId::Wither | CardId::Beckon | CardId::Infection | CardId::Toxic | CardId::BadLuck
        | CardId::Debt | CardId::Decay | CardId::Doubt | CardId::Regret | CardId::Shame => {
            1 << CardHook::TurnEndInHandHooks as u32
        }
        CardId::Void => 1 << CardHook::AfterCardDrawnHooks as u32,
        // IChoosable.OnChosen, called by Knowledge Demon's Curse of Knowledge choice.
        CardId::Disintegration | CardId::MindRot | CardId::SlothStatus | CardId::WasteAway => {
            1 << CardHook::ChosenHooks as u32
        }
        CardId::DrumOfBattleCard => 1 << CardHook::AfterCardExhaustedHooks as u32,
        // C# Midnight.AfterCardEnteredCombat / AfterCardExhausted.
        CardId::Midnight => (1 << CardHook::AfterCardEnteredCombatHooks as u32)
            | (1 << CardHook::AfterCardExhaustedHooks as u32),
        // fire: cards/ironclad.py:1534-1556
        CardId::Stomp => (1 << CardHook::AfterCardEnteredCombatHooks as u32)
            | (1 << CardHook::BeforeCardPlayedHooks as u32),
        // fire: cards/status.py:1710-1715
        CardId::Guilty => 1 << CardHook::AfterCombatEndHooks as u32,
        // fire: cards/status.py:1731-1740
        CardId::Normality | CardId::Enthralled => 1 << CardHook::ShouldPlayHooks as u32,
        // fire: cards/silent.py PINPOINT entered-combat + after-card-played hooks
        CardId::Pinpoint => (1 << CardHook::AfterCardEnteredCombatHooks as u32)
            | (1 << CardHook::AfterCardPlayedHooks as u32),
        // fire: cards/silent.py GRAND_FINALE playability hook
        CardId::GrandFinale => 1 << CardHook::PlayabilityHooks as u32,
        // fire: cards/status.py:1200-1204
        CardId::Shiv => 1 << CardHook::TargetTypeHooks as u32,
        // c2: cards/defect.py ROCKET_PUNCH after_card_generated_for_combat
        CardId::RocketPunch => 1 << CardHook::AfterCardGeneratedForCombatHooks as u32,
        // c3: cards/regent.py
        CardId::KinglyKick | CardId::KinglyPunch => 1 << CardHook::AfterCardDrawnHooks as u32,
        // Bombardment.cs:44-51: AfterAutoPrePlayPhaseEnteredEarly listener.
        CardId::Bombardment => 1 << CardHook::BeforeHandDrawHooks as u32,
        CardId::MakeItSo => 1 << CardHook::LateEffects as u32,
        CardId::SovereignBlade => 1 << CardHook::TargetTypeHooks as u32,
        // C# MadScience.TargetType / GainsBlock are determined by TinkerTimeType.
        CardId::MadScience => (1 << CardHook::TargetTypeHooks as u32)
            | (1 << CardHook::GainsBlockHooks as u32),
        // cards/status.py CLASH playability.
        CardId::Clash => 1 << CardHook::PlayabilityHooks as u32,
        _ => 0,
    }
}

/// True when this card registers an in-combat card hook the engine does not call yet.
/// (Self-mutating damage/block cards only matter to `upgrade_card`, which ports them.)
pub fn has_unwired_card_hook(id: CardId) -> bool {
    CARD_HOOKS[id.index()] & !(RUN_ONLY_CARD_HOOKS | wired_card_hooks(id) | auto_post_play_legacy_hooks(id)) != 0
}

/// C# callbacks remapped out of the frozen r7 hook enum into TurnEndWalk tier zero.
pub(crate) const fn auto_post_play_legacy_hooks(id: CardId) -> u32 {
    match id {
        // Models/Cards/IAmInvincible.cs:29-36: AfterAutoPostPlayPhaseEntered.
        CardId::IAmInvincible => 1 << CardHook::AfterTurnEndHooks as u32,
        // Models/Cards/HowlFromBeyond.cs:32-38: AfterAutoPostPlayPhaseEntered.
        CardId::HowlFromBeyond => 1 << CardHook::BeforeHandDrawHooks as u32,
        _ => 0,
    }
}

/// Legacy snapshot ingestion boundary; retained cards store numeric identities.
pub fn enchantment_name(name: &str) -> Option<EnchantmentId> {
    EnchantmentId::from_name(name)
}

/// The combat_vars keys r7 reads or writes, as typed fields (r7 keeps a str-keyed dict).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct CombatVars {
    /// Provenance of FranticEscape.OnPlay's AddThisCombat(1) modifiers.
    /// Observation-only: never participates in gameplay cost calculation.
    pub frantic_escape_cost_increase: i32,
    /// TheScythe.IncreasedDamage, independent of other combat damage modifiers.
    pub scythe_growth: i32,
    /// GeneticAlgorithm.IncreasedBlock, separate from CurrentBlock.
    pub genetic_algorithm_growth: i32,
    pub turn_star_cost_override: Option<i32>,
    pub combat_star_cost_override: Option<i32>,
    pub stars_spent_for_play: Option<i32>,
    pub is_clone: bool,
    pub is_dupe: bool,
    /// CardModel.DupeOf: the combat card a dupe was created from (CreateDupe).
    pub dupe_of: Option<KRef>,
    pub sly_this_turn: bool,
    pub return_before_hand_draw_round: Option<i32>,
    pub enchant_momentum_bonus: i32,
    pub enchant_used_vigorous: bool,
    pub enchant_used_glam: bool,
    pub enchant_used_swift: bool,
    pub enchant_used_sown: bool,
    pub affliction: Option<CardAffliction>,
    pub affliction_amount: i32,
    /// Hex tracks whether it introduced Ethereal so removal does not erase a card's native keyword.
    pub affliction_added_ethereal: bool,
    /// The DampenPower instance that temporarily downgraded this card. Each player's Dampen
    /// restores only its own downgradedCardsToOldUpgradeLevels, whoever owns the card later.
    pub dampened_by: Option<crate::creature::PRef>,
    /// Upgrade levels past the first that Dampen removed (DampenPower's old CurrentUpgradeLevel - 1).
    pub dampened_repeat_upgrades: i32,
    /// TheShot's private exhausted-card counter (Models/Cards/TheShot.cs), cloned by value.
    pub fool_cards_exhausted: i32,
    /// MourningBlow's replacement, created during its last OnPlay and consumed after
    /// the result-pile move (CardModel.TransformIntoAfterPlay).
    pub fool_transform_after_play: Option<KRef>,
}

impl core::fmt::Debug for CombatVars {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // screen-v2 selector evidence includes this Debug representation.
        // Preserve existing zero-provenance identities; nonzero provenance
        // remains part of the exact shape and cannot reuse a zero-state proof.
        let mut d=f.debug_struct("CombatVars");
        d.field("scythe_growth",&self.scythe_growth)
            .field("turn_star_cost_override",&self.turn_star_cost_override)
            .field("combat_star_cost_override",&self.combat_star_cost_override)
            .field("stars_spent_for_play",&self.stars_spent_for_play)
            .field("is_clone",&self.is_clone)
            .field("is_dupe",&self.is_dupe)
            .field("sly_this_turn",&self.sly_this_turn)
            .field("return_before_hand_draw_round",&self.return_before_hand_draw_round)
            .field("enchant_momentum_bonus",&self.enchant_momentum_bonus)
            .field("enchant_used_vigorous",&self.enchant_used_vigorous)
            .field("enchant_used_glam",&self.enchant_used_glam)
            .field("enchant_used_swift",&self.enchant_used_swift)
            .field("enchant_used_sown",&self.enchant_used_sown)
            .field("affliction",&self.affliction)
            .field("affliction_amount",&self.affliction_amount)
            .field("affliction_added_ethereal",&self.affliction_added_ethereal)
            .field("dampened",&self.dampened_by.is_some());
        if self.frantic_escape_cost_increase != 0 {
            d.field("frantic_escape_cost_increase",&self.frantic_escape_cost_increase);
        }
        if self.genetic_algorithm_growth != 0 {
            d.field("genetic_algorithm_growth",&self.genetic_algorithm_growth);
        }
        if self.dupe_of.is_some() {
            d.field("dupe_of",&self.dupe_of);
        }
        if self.dampened_repeat_upgrades != 0 {
            d.field("dampened_repeat_upgrades",&self.dampened_repeat_upgrades);
        }
        if self.fool_cards_exhausted != 0 {
            d.field("fool_cards_exhausted",&self.fool_cards_exhausted);
        }
        if self.fool_transform_after_play.is_some() {
            d.field("fool_transform_after_play",&self.fool_transform_after_play);
        }
        d.finish()
    }
}

/// C# LocalCostModifierExpiration (combat-local modifiers disappear with the combat card).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostExpiry { Combat, Turn, Played, TurnOrPlayed }

#[derive(Clone, Debug)]
struct EnergyCostModifier {
    amount: i32,
    relative: bool,
    reduce_only: bool,
    expiry: CostExpiry,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub id: CardId,
    pub upgraded: bool,
    /// Upgrades past the first (CardModel.CurrentUpgradeLevel - 1) for cards
    /// whose MaxUpgradeLevel exceeds one; always 0 for ordinary cards.
    pub repeat_upgrades: i32,
    pub cost: i32,
    pub original_cost: i32,
    /// C# CardEnergyCost._localModifiers, in application order. `cost` caches the local result
    /// except for X cards, whose wire representation retains the factory's X sentinel.
    cost_modifiers: Vec<EnergyCostModifier>,
    pub card_type: CardType,
    pub target: TargetType,
    pub rarity: CardRarity,
    pub damage: Option<i32>,
    pub block: Option<i32>,
    /// `KW_*` bits.
    pub keywords: u16,
    pub(crate) keywords_added_from_outside: u16,
    pub(crate) keywords_removed_from_outside: u16,
    /// Bit i set = `CardTag::ALL[i]`; already merged with r7's reference canonical tags.
    pub tags: u16,
    pub gen_combat: bool,
    pub gen_modifiers: bool,
    /// Effect vars in r7 dict insertion order.
    pub vars: ArrayVec<(VarKey, i32), MAX_CARD_VARS>,
    pub enchantments: ArrayVec<(EnchantmentId, i32), 2>,
    pub instance_id: u32,
    /// CardModel.FloorAddedToDeck is null until the card enters a run deck.
    /// SerializableCard.floor_added_to_deck is preserved across load, clone and upgrade.
    pub floor_added_to_deck: Option<i32>,
    pub x_cost: bool,
    pub star_cost: i32,
    pub star_x: bool,
    pub turn_end_in_hand: bool,
    pub replay: i32,
    pub single_turn_retain: bool,
    pub bound: bool,
    pub energy_spent: i32,
    /// CardEnergyCost.CapturedXValue, before Hook.ModifyXValue (e.g. Chemical X).
    pub captured_x: i32,
    pub owner: CId,
    pub cv: CombatVars,
    /// Index of the persistent deck card this combat copy came from (`_deck_version`).
    pub deck_version: Option<u16>,
    /// Owner of the persistent DeckVersion, independent of a combat copy's
    /// current Owner (TheBall may give that copy to another player).
    pub deck_owner: CId,
}

#[inline]
pub fn tag_bits(tags: &[CardTag]) -> u16 {
    const { assert!(CardTag::COUNT <= u16::BITS as usize) };
    tags.iter().fold(0u16, |acc, t| acc | (1 << t.index()))
}

impl Card {
    /// Scalar published by the frozen card DTO for the C# afflictions ported
    /// explicitly here; Bound keeps its existing frozen-wire representation.
    pub fn observation_affliction_amount(&self)->i32 {
        match self.cv.affliction {
            Some(CardAffliction::Smog|CardAffliction::Entangled|CardAffliction::Tainted)=>self.cv.affliction_amount,
            // These existing C# afflictions use marker-only frozen DTO state
            // when no explicit amount is stored. Do not erase their presence.
            Some(CardAffliction::Galvanized|CardAffliction::Hexed|CardAffliction::Ringing)=>
                if self.cv.affliction_amount==0 {1} else {self.cv.affliction_amount},
            _=>i32::from(self.bound),
        }
    }
    /// `create_card(card_id, upgraded)` from the generated factory table.
    pub fn from_factory(id: CardId, upgraded: bool, instance_id: u32) -> Option<Card> {
        let info = card_info(id, upgraded)?;
        Some(Card {
            id,
            upgraded: info.upgraded,
            repeat_upgrades: 0,
            cost: info.cost,
            original_cost: info.cost,
            cost_modifiers: Vec::new(),
            card_type: info.card_type,
            target: info.target,
            rarity: info.rarity,
            damage: info.damage,
            block: info.block,
            keywords: info.keywords,
            keywords_added_from_outside: 0,
            keywords_removed_from_outside: 0,
            tags: tag_bits(info.tags),
            gen_combat: info.gen_combat,
            gen_modifiers: info.gen_modifiers,
            vars: info.vars.iter().copied().collect(),
            enchantments: info.enchantments.iter().copied().collect(),
            instance_id,
            floor_added_to_deck: None,
            x_cost: info.x_cost,
            star_cost: info.star_cost,
            star_x: info.star_x,
            turn_end_in_hand: info.turn_end_in_hand,
            replay: info.replay,
            single_turn_retain: info.single_turn_retain,
            bound: false,
            energy_spent: 0,
            captured_x: 0,
            owner: 0,
            cv: CombatVars::default(),
            deck_version: None,
            deck_owner: 0,
        })
    }

    /// CardModel.FromSerializable applies Enchantment.ModifyCard during loading.
    pub fn apply_static_enchantment(&mut self, name: impl TryInto<EnchantmentId>, amount: i32) -> bool {
        enchant::apply_static_enchantment(self, name, amount)
    }

    /// CardModel.MaxUpgradeLevel; DingyDagger.cs overrides it with 999999999.
    pub fn max_upgrade_level(id: CardId) -> i32 {
        if id == CardId::DingyDagger { 999_999_999 } else { 1 }
    }

    /// CardModel.CurrentUpgradeLevel.
    pub fn current_upgrade_level(&self) -> i32 {
        self.upgraded as i32 + self.repeat_upgrades
    }

    /// CardModel.CompareTo (0.113.0, CardModel.cs:2473-2525), given each card's
    /// already resolved `EnergyCost.GetResolved()`. Ordinal ModelId entries, then
    /// upgrade level, enchantment, affliction, resolved cost, base replays and the
    /// shared DynamicVars in ordinal key order; VarKey is declared in that order
    /// (build.rs collects the keys in a BTreeSet).
    pub fn model_cmp(&self, other: &Card, cost: i32, other_cost: i32) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let entry = |c: &Card| card_info(c.id, c.upgraded).or(card_info(c.id, !c.upgraded))
            .map_or(c.id.name(), |info| info.entry);
        let enchantment = |c: &Card| c.enchantments.first().map(|&(id, _)| id.name());
        let order = entry(self).cmp(entry(other))
            .then(self.current_upgrade_level().cmp(&other.current_upgrade_level()))
            .then_with(|| model_id_cmp(enchantment(self), enchantment(other)))
            .then_with(|| model_id_cmp(self.cv.affliction.map(CardAffliction::model_name),
                other.cv.affliction.map(CardAffliction::model_name)))
            .then(cost.cmp(&other_cost))
            .then(self.replay.cmp(&other.replay));
        if order != Ordering::Equal { return order; }
        let mut vars: ArrayVec<_, MAX_CARD_VARS> = self.vars.iter().copied().collect();
        vars.sort_unstable_by_key(|&(key, _)| key);
        vars.iter().find_map(|&(key, value)| other.var(key).map(|v| value.cmp(&v)).filter(|o| o.is_ne()))
            .unwrap_or(Ordering::Equal)
    }

    /// CardModel.IsUpgradable for combat selectors.
    pub fn is_upgradable(&self) -> bool {
        if self.upgraded {
            self.current_upgrade_level() < Self::max_upgrade_level(self.id)
        } else {
            card_info(self.id, false).is_some_and(|info| info.upgradable)
        }
    }

    /// CardModel.UpgradeInternal on an already-upgraded repeatable card:
    /// CurrentUpgradeLevel increments before OnUpgrade runs.
    pub(crate) fn repeat_upgrade(&mut self) -> bool {
        if !self.upgraded || self.current_upgrade_level() >= Self::max_upgrade_level(self.id) {
            return false;
        }
        self.repeat_upgrades += 1;
        // DingyDagger.cs:78 OnUpgrade: Damage += 3 + CurrentUpgradeLevel.
        let delta = crate::content::dingy_upgrade_delta(self.current_upgrade_level());
        self.damage = Some(self.damage.unwrap_or(0) + delta);
        if let Some(v) = self.vars.iter_mut().find(|(key, _)| *key == VarKey::Damage) {
            v.1 += delta;
        }
        true
    }

    /// `CardInstance.clone(new_id)`; `combat_vars` gains `_is_clone`.
    pub fn clone_with_id(&self, instance_id: u32) -> Card {
        let mut c = self.clone();
        c.instance_id = instance_id;
        c.cv.is_clone = true;
        // DampenPower re-upgrades only the card instances it downgraded (its
        // downgradedCardsToOldUpgradeLevels dictionary); a clone made later is not one of them.
        c.cv.dampened_by = None;
        c.cv.dampened_repeat_upgrades = 0;
        c.energy_spent = 0;
        c
    }

    #[inline] pub fn has_kw(&self, kw: u16) -> bool { self.keywords & kw != 0 }
    pub fn add_keyword(&mut self, kw: u16) {
        self.keywords |= kw;
        self.keywords_added_from_outside |= kw;
        self.keywords_removed_from_outside &= !kw;
    }

    pub fn remove_keyword(&mut self, kw: u16) {
        self.keywords &= !kw;
        self.keywords_removed_from_outside |= kw;
        self.keywords_added_from_outside &= !kw;
    }

    pub fn restore_keywords_after_downgrade(&mut self, canonical: u16) {
        self.keywords = (canonical | self.keywords_added_from_outside)
            & !self.keywords_removed_from_outside;
    }
    #[inline] pub fn exhausts(&self) -> bool { self.has_kw(KW_EXHAUST) }
    #[inline] pub fn is_unplayable(&self) -> bool { self.has_kw(KW_UNPLAYABLE) }
    #[inline] pub fn is_ethereal(&self) -> bool { self.has_kw(KW_ETHEREAL) }
    #[inline] pub fn is_innate(&self) -> bool { self.has_kw(KW_INNATE) }
    #[inline] pub fn is_retain(&self) -> bool { self.has_kw(KW_RETAIN) }
    #[inline] pub fn is_sly(&self) -> bool { self.has_kw(KW_SLY) || self.cv.sly_this_turn }
    #[inline] pub fn should_retain_this_turn(&self) -> bool { self.is_retain() || self.single_turn_retain }
    #[inline] pub fn has_tag(&self, tag: CardTag) -> bool { self.tags & (1 << tag.index()) != 0 }
    #[inline] pub fn is_status(&self) -> bool { self.card_type == CardType::Status }

    #[inline]
    pub fn var(&self, key: VarKey) -> Option<i32> {
        self.vars.iter().find(|(k, _)| *k == key).map(|&(_, v)| v)
    }

    pub(crate) fn my_shinies_hit_count(&self, gold: i32) -> i32 {
        let divisor = self.var(VarKey::Gold).unwrap_or(25).max(1) as i64;
        let base = self.var(VarKey::CalcBase).unwrap_or(1) as i64;
        let extra = self.var(VarKey::CalcExtra).unwrap_or(1) as i64;
        ((base * divisor + extra * i64::from(gold)) / divisor) as i32
    }

    /// C# CardEnergyCost.GetWithModifiers / LocalCostModifier.Modify. Clamp only after all
    /// modifiers (including global modifiers in Combat::modified_card_cost) have run.
    pub fn local_energy_cost(&self) -> i32 {
        // CardEnergyCost's constructor sets Canonical and _base to zero for CostsX.
        if self.x_cost {
            return 0;
        }
        if self.original_cost < 0 {
            return self.original_cost;
        }
        self.cost_modifiers.iter().fold(self.original_cost, |cost, m| {
            let next = if m.relative { cost + m.amount } else { m.amount };
            if m.reduce_only { cost.min(next) } else { next }
        })
    }

    fn refresh_energy_cost(&mut self) {
        if self.x_cost {
            self.cost = self.original_cost;
            return;
        }
        let cost = self.local_energy_cost();
        self.cost = if self.original_cost < 0 { cost } else { cost.max(0) };
    }

    /// C# CardEnergyCost.SetThisCombat/SetThisTurn/SetUntilPlayed/SetThisTurnOrUntilPlayed.
    pub fn set_energy_cost(&mut self, amount: i32, expiry: CostExpiry, reduce_only: bool) {
        if amount == 0 && card_info(self.id, false).is_some_and(|info| info.cost < 0) && !self.x_cost {
            return;
        }
        self.cost_modifiers.push(EnergyCostModifier { amount, relative: false, reduce_only, expiry });
        self.refresh_energy_cost();
    }

    /// C# CardEnergyCost.AddThisCombat/AddThisTurn/AddUntilPlayed.
    pub fn add_energy_cost(&mut self, amount: i32, expiry: CostExpiry) {
        if amount != 0 {
            self.cost_modifiers.push(EnergyCostModifier { amount, relative: true, reduce_only: false, expiry });
            self.refresh_energy_cost();
        }
    }

    pub fn add_combat_cost(&mut self, amount: i32) {
        self.add_energy_cost(amount, CostExpiry::Combat);
    }

    /// C# CardEnergyCost.SetCustomBaseCost / ResetForDowngrade.
    pub fn set_base_energy_cost(&mut self, amount: i32) {
        self.original_cost = amount;
        self.refresh_energy_cost();
    }

    /// r7 persistent snapshots store a current local cost separately from the base.
    /// A persistent override has no turn/play expiration in that source representation.
    pub fn load_persistent_energy_cost(&mut self, current: i32, base: i32) {
        self.set_base_energy_cost(base);
        if current != base {
            self.set_energy_cost(current, CostExpiry::Combat, false);
        }
    }

    /// C# CardEnergyCost.UpgradeBy also lowers every absolute modifier to the new base.
    pub fn upgrade_energy_cost(&mut self, amount: i32) {
        if !self.x_cost && amount < self.original_cost {
            for m in &mut self.cost_modifiers {
                if !m.relative {
                    m.amount = m.amount.min(amount);
                }
            }
        }
        self.set_base_energy_cost(amount);
    }

    pub(crate) fn apply_canonical_energy_upgrade(&mut self, base_cost:i32, upgraded_cost:i32) {
        let delta=upgraded_cost-base_cost;
        if delta!=0 {
            self.upgrade_energy_cost((self.original_cost+delta).max(0));
        } else {
            self.refresh_energy_cost();
        }
    }

    /// C# CardEnergyCost.AfterCardPlayedCleanup, once after the complete play wrapper,
    /// not between repeats of a single play.
    pub fn after_card_played_cost_cleanup(&mut self) {
        self.cost_modifiers.retain(|m| !matches!(m.expiry, CostExpiry::Played | CostExpiry::TurnOrPlayed));
        self.refresh_energy_cost();
        // TemporaryCardCost.ThisTurn clears on either turn end or card play.
        self.cv.turn_star_cost_override = None;
    }

    /// `CardInstance.end_of_turn_cleanup`.
    pub fn end_of_turn_cleanup(&mut self) {
        self.single_turn_retain = false;
        self.bound = false;
        if self.cv.affliction == Some(CardAffliction::Bound) {
            self.cv.affliction = None;
            self.cv.affliction_amount = 0;
        }
        self.cv.sly_this_turn = false;
        self.cost_modifiers.retain(|m| !matches!(m.expiry, CostExpiry::Turn | CostExpiry::TurnOrPlayed));
        self.refresh_energy_cost();
        self.cv.turn_star_cost_override = None;
    }
}
