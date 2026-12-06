//! GameMode.Dread rules ported from the original 0.114.0 game.
//!
//! Run construction and act lifecycle are `Runs/RunState.cs:148-227` and
//! `Models/Dread/DreadRunModel.cs:12-83`. Monster deltas are the `IsDread` branches in
//! `Models/Monsters/*.cs`; dominion amounts are `Models/Dread/Dominions/*.cs`.

use crate::{
    card::{CId, KRef},
    choice::{ChoiceSrc, Resolver},
    combat::{Combat, PileKind, PilePos},
    identity::EncounterId,
    tables::{CardId, MonsterKind, PowerId, RoomType},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    Standard,
    Dread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dominion {
    Aeonglass,
    CeremonialBeast,
    Insatiable,
    KaiserCrab,
    Kin,
    KnowledgeDemon,
    LagavulinMatriarch,
    Queen,
    SoulFysh,
    TestSubject,
    Vantom,
    WaterfallGiant,
}

impl Dominion {
    /// `EncounterModel.GetDominion` overrides in `Models/Encounters/*Boss.cs`.
    pub fn for_encounter(encounter: EncounterId) -> Option<Self> {
        Some(match encounter {
            EncounterId::AeonglassBoss => Self::Aeonglass,
            EncounterId::CeremonialBeastBoss => Self::CeremonialBeast,
            EncounterId::TheInsatiableBoss => Self::Insatiable,
            EncounterId::KaiserCrabBoss => Self::KaiserCrab,
            EncounterId::TheKinBoss => Self::Kin,
            EncounterId::KnowledgeDemonBoss => Self::KnowledgeDemon,
            EncounterId::LagavulinMatriarchBoss => Self::LagavulinMatriarch,
            EncounterId::QueenBoss => Self::Queen,
            EncounterId::SoulFyshBoss => Self::SoulFysh,
            EncounterId::TestSubjectBoss => Self::TestSubject,
            EncounterId::VantomBoss => Self::Vantom,
            EncounterId::WaterfallGiantBoss => Self::WaterfallGiant,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Aeonglass => "AEONGLASS_DOMINION",
            Self::CeremonialBeast => "CEREMONIAL_BEAST_DOMINION",
            Self::Insatiable => "INSATIABLE_DOMINION",
            Self::KaiserCrab => "KAISER_CRAB_DOMINION",
            Self::Kin => "KIN_DOMINION",
            Self::KnowledgeDemon => "KNOWLEDGE_DEMON_DOMINION",
            Self::LagavulinMatriarch => "LAGAVULIN_MATRIARCH_DOMINION",
            Self::Queen => "QUEEN_DOMINION",
            Self::SoulFysh => "SOUL_FYSH_DOMINION",
            Self::TestSubject => "TEST_SUBJECT_DOMINION",
            Self::Vantom => "VANTOM_DOMINION",
            Self::WaterfallGiant => "WATERFALL_GIANT_DOMINION",
        }
    }
}

// `Models/Monsters/{CeremonialBeast,LagavulinMatriarch,TheInsatiable}.cs` MinInitialHp.
pub(crate) fn monster_hp_bonus(kind: MonsterKind) -> i32 {
    match kind {
        MonsterKind::CeremonialBeast => 30,
        MonsterKind::LagavulinMatriarch => 22,
        MonsterKind::TheInsatiable => 20,
        _ => 0,
    }
}

// `Models/Monsters/Crusher.cs:92-101` and `Rocket.cs:67-76`.
pub(crate) const DREAD_PLATING: i32 = 14;
// `Models/Monsters/CeremonialBeast.cs:77-86`, applied by StunMove at :239-245.
pub(crate) const DREAD_CEREMONIAL_RITUAL: i32 = 2;
// `Models/Monsters/WaterfallGiant.cs:86-95`, added by every Steam Boost application.
pub(crate) const DREAD_STEAM_BOOST_BONUS: i32 = 1;
// `Models/Monsters/KnowledgeDemon.cs:79-88`.
pub(crate) const DREAD_DISINTEGRATION_DAMAGE: [i32; 3] = [8, 9, 10];

// `Models/Monsters/{LagavulinMatriarch,Rocket,TorchHeadAmalgam}.cs` damage properties.
pub(crate) fn attack_damage_bonus(kind: MonsterKind, state: &str) -> i32 {
    match (kind, state) {
        (MonsterKind::LagavulinMatriarch, "SLASH2_MOVE") => 2,
        (MonsterKind::Rocket, "ROCKET_CLAW_MOVE") => 5,
        (MonsterKind::TorchHeadAmalgam, "STRONG_TACKLE_MOVE") => 5,
        _ => 0,
    }
}

// `Models/Monsters/{Aeonglass,SoulFysh}.cs` status-intent amounts.
pub(crate) fn status_card_bonus(kind: MonsterKind, state: &str) -> i32 {
    match (kind, state) {
        (MonsterKind::Aeonglass, "INCREASING_INTENSITY_MOVE") => 1,
        (MonsterKind::SoulFysh, "BECKON_MOVE") => 1,
        _ => 0,
    }
}

pub(crate) fn adjust_intent(
    intent: &mut crate::tables::IntentDef,
    kind: MonsterKind,
    state: &str,
    dread: bool,
) {
    if !dread {
        return;
    }
    if matches!(
        intent.kind,
        crate::tables::IntentType::Attack
            | crate::tables::IntentType::MultiAttack
            | crate::tables::IntentType::DeathBlow
    ) {
        intent.damage += attack_damage_bonus(kind, state);
    }
    if intent.kind == crate::tables::IntentType::StatusCard {
        intent.cards += status_card_bonus(kind, state);
    }
}

// `Models/Dread/Dominions/CeremonialBeastDominion.cs:16-25`.
const CEREMONIAL_RITUAL: i32 = 1;
// `Models/Dread/Dominions/KaiserCrabDominion.cs:14-39`.
const KAISER_PLATING: i32 = 7;
// `Models/Dread/Dominions/TestSubjectDominion.cs:13-19`.
const TEST_SUBJECT_STRENGTH: i32 = 3;
// `Models/Dread/Dominions/KinDominion.cs:13-33`.
const KIN_DEBUFF: i32 = 2;
// `Models/Dread/Dominions/QueenDominion.cs:14-35`.
const QUEEN_DEBUFF: i32 = 3;
// `Models/Dread/Dominions/VantomDominion.cs:16-68`.
const VANTOM_NORMAL_SLIPPERY: i32 = 1;
const VANTOM_ELITE_SLIPPERY: i32 = 2;
// `Models/Dread/Dominions/WaterfallGiantDominion.cs:14-57`.
const WATERFALL_MULTI_EXPLOSIVE: i32 = 3;
const WATERFALL_WEAK_EXPLOSIVE: i32 = 4;
const WATERFALL_NORMAL_EXPLOSIVE: i32 = 5;
const WATERFALL_ELITE_EXPLOSIVE: i32 = 7;

fn waterfall_explosive(encounter: EncounterId, enemy_count: usize, room: RoomType) -> i32 {
    if enemy_count > 1 {
        WATERFALL_MULTI_EXPLOSIVE
    } else if encounter.name().ends_with("_WEAK") {
        WATERFALL_WEAK_EXPLOSIVE
    } else if room == RoomType::Elite {
        WATERFALL_ELITE_EXPLOSIVE
    } else {
        WATERFALL_NORMAL_EXPLOSIVE
    }
}

/// `DominionModel.AfterCreatureAddedToCombat` followed by `AfterRoomEntered` and
/// `BeforeCombatStart`, in the order the hooks run in `DominionModel.cs:52-93`.
pub(crate) fn apply_dominion(c: &mut Combat, encounter: EncounterId, room: RoomType) {
    let Some(dominion) = c.run.dominion else {
        return;
    };
    let enemies = c.enemies.to_vec();
    let explosive = waterfall_explosive(encounter, enemies.len(), room);
    c.dominion_explosive = explosive;
    for &enemy in &enemies {
        match dominion {
            Dominion::CeremonialBeast => {
                let _ = c.apply_power_to(enemy, PowerId::Ritual, CEREMONIAL_RITUAL, None);
            }
            Dominion::KaiserCrab => {
                let _ = c.apply_power_to(enemy, PowerId::Plating, KAISER_PLATING, None);
            }
            Dominion::TestSubject => {
                let _ = c.apply_power_to(enemy, PowerId::Strength, TEST_SUBJECT_STRENGTH, None);
            }
            _ => {}
        }
    }
    for &player in &c.living_players() {
        match dominion {
            Dominion::Aeonglass => {
                let _ = c.apply_power_to(player, PowerId::AeonglassDominion, 1, None);
            }
            Dominion::Insatiable => {
                let _ = c.apply_power_to(player, PowerId::InsatiableDominion, 1, None);
            }
            Dominion::Kin => {
                let _ = c.apply_power_to(player, PowerId::Weak, KIN_DEBUFF, None);
                let _ = c.apply_power_to(player, PowerId::Frail, KIN_DEBUFF, None);
            }
            Dominion::LagavulinMatriarch => {
                let _ = c.apply_power_to(player, PowerId::LagavulinMatriarchDominion, 1, None);
            }
            Dominion::Queen => {
                let _ = c.apply_power_to(player, PowerId::YouAreMine, QUEEN_DEBUFF, None);
            }
            _ => {}
        }
    }
    match dominion {
        Dominion::Vantom => {
            let amount = if room == RoomType::Elite {
                VANTOM_ELITE_SLIPPERY
            } else {
                VANTOM_NORMAL_SLIPPERY
            };
            for enemy in enemies {
                c.apply_power_to(enemy, PowerId::Slippery, amount, None);
            }
        }
        Dominion::WaterfallGiant => {
            for enemy in enemies {
                c.apply_power_to(enemy, PowerId::Explosive, explosive, None);
            }
        }
        Dominion::SoulFysh => {
            for player in c.living_players() {
                c.create_card_in_pile(
                    player,
                    CardId::Beckon,
                    false,
                    PileKind::Draw,
                    PilePos::Random,
                );
            }
        }
        _ => {}
    }
}

/// `DominionModel.AfterCreatureAddedToCombat` for enemies summoned after room entry.
pub(crate) fn after_creature_added(c: &mut Combat, enemy: CId) {
    match c.run.dominion {
        Some(Dominion::CeremonialBeast) => {
            let _ = c.apply_power_to(enemy, PowerId::Ritual, CEREMONIAL_RITUAL, None);
        }
        Some(Dominion::KaiserCrab) => {
            let _ = c.apply_power_to(enemy, PowerId::Plating, KAISER_PLATING, None);
        }
        Some(Dominion::TestSubject) => {
            let _ = c.apply_power_to(enemy, PowerId::Strength, TEST_SUBJECT_STRENGTH, None);
        }
        Some(Dominion::Vantom) => {
            let _ = c.apply_power_to(enemy, PowerId::Slippery, VANTOM_NORMAL_SLIPPERY, None);
        }
        Some(Dominion::WaterfallGiant) if !c.has_power(enemy, PowerId::Minion) => {
            let _ = c.apply_power_to(enemy, PowerId::Explosive, c.dominion_explosive, None);
        }
        _ => {}
    }
}

/// `KnowledgeDemonDominion.BeforeHandDraw` in
/// `Models/Dread/Dominions/KnowledgeDemonDominion.cs:22-38`.
pub(crate) fn before_hand_draw(c: &mut Combat, player: CId) {
    if c.run.dominion != Some(Dominion::KnowledgeDemon)
        || c.players[player].turn_number > 1
        || c.cr(player).is_dead()
    {
        return;
    }
    let mut cards: ArrayVec<KRef, 2> = ArrayVec::new();
    for id in [CardId::SlothStatus, CardId::AmnesiaCard] {
        let Some(card) = c.new_card(player, id, false) else {
            return;
        };
        cards.push(card);
    }
    let resolver = Resolver {
        src: ChoiceSrc::Monster(MonsterKind::KnowledgeDemon),
        k: 0,
        target: Some(player),
        step: 0,
        arg: 1,
    };
    c.request_card_choice_for_player(player, &cards, PileKind::None, resolver, false);
}

pub(crate) fn resolve(c: &mut Combat, resolver: Resolver, selected: &[KRef]) -> bool {
    let ChoiceSrc::Monster(MonsterKind::KnowledgeDemon) = resolver.src else {
        return false;
    };
    if resolver.arg != 1 {
        return false;
    }
    if let Some(&card) = selected.first() {
        let owner = c.cards[card as usize].owner;
        let power = match c.cards[card as usize].id {
            CardId::SlothStatus => Some((PowerId::Sloth, 3)),
            CardId::AmnesiaCard => Some((PowerId::Amnesia, 1)),
            _ => None,
        };
        if let Some((power, amount)) = power {
            c.creature_apply_power(owner, power, amount, Some(owner), Some(card), false, false);
        }
    }
    true
}

use arrayvec::ArrayVec;
