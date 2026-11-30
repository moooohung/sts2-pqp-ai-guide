//! Descriptor links (OBS_FINAL_DESIGN.md §2.3): after a state is encoded, every model row
//! (card, relic, potion, power, orb, enchantment/affliction) is linked to the rows its game
//! code acts on in this state — Applies, Reads, Modifies, Selects — and to per-seat Concept
//! hubs. Selectors come from the generated, game-derived `links()` table; owners and sides
//! are read from the encoded rows, so solo, multiplayer and team states share one pass.
use super::*;
use std::collections::BTreeMap;
include!(concat!(env!("OUT_DIR"), "/gen_descriptors.rs"));

/// C# card pool a card belongs to (CardPoolModel lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolOf { Character(sts2_sim::character::Character), Colorless, Curse, Status, Token }

/// What a link points at in the current state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selector {
    /// PowerId ordinal: live Power rows of that id (or the creature in scope lacking it), and the hub.
    Power(u16),
    /// OrbType ordinal: the seat's orbs of that type, and the hub.
    Orb(u16),
    OrbAll,
    /// The seat's pets (Osty), and the hub.
    Pet,
    /// CardType ordinal filter over the seat's hand.
    Hand(Option<u16>),
    /// PileKind ordinal: the seat's pile summary.
    Pile(u16),
    /// Opposing creatures with a displayed attack.
    Attackers,
    /// RewardKind ordinal (None: every reward row).
    Reward(Option<u16>),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Concept { Power(u16), Orb(u16), Pet }

/// A link's target: an encoded row, or the (seat, concept) hub emitted after the rows.
#[derive(Clone, Copy)]
enum Target { Row(usize), Hub(u8, Concept) }

/// Card detail[4]: the card's pool relative to its owner's character.
pub(crate) fn card_pool_relation(card: CardId, owner: Option<sts2_sim::character::Character>) -> ContentId {
    let name = match card_pool(card.index()) {
        Some(PoolOf::Character(pool)) => match owner { Some(own) if own == pool => "Own", Some(_) => "OtherCharacter", None => "Other" },
        Some(PoolOf::Colorless) => "Colorless", Some(PoolOf::Curse) => "Curse",
        Some(PoolOf::Status) => "Status", Some(PoolOf::Token) => "Token", None => "Other",
    };
    let index = Namespace::CardPool.registry().unwrap().names.iter().position(|n| *n == name).unwrap();
    id(Namespace::CardPool, index)
}
pub(crate) fn turn_end_in_hand_card(card: CardId) -> bool { turn_end_in_hand(card.index()) }
/// CardPreview detail[5]: the power the card's preview variable applies (EndOfDays'
/// PowerVar<DoomPower>), the same token as the live Power row it will add to.
pub(crate) fn preview_power_token(card: usize, variable: ContentId) -> ContentId {
    if variable.namespace != Namespace::PublicVariable { return ContentId::ABSENT; }
    usize::from(variable.value).checked_sub(1).and_then(|index| Namespace::PublicVariable.registry().unwrap().names.get(index))
        .and_then(|name| preview_power(card, name)).map_or(ContentId::ABSENT, |power| id(Namespace::PowerId, power))
}
/// Card flags of the descriptor observation: TurnEndInHand, and the Unplayable / Retain keywords
/// (CardModel.Keywords.Contains, not the single-turn retain that Retained also carries).
pub(crate) fn descriptor_card_flags(flags: &mut KnownFlags, card: CardId, unplayable: bool, retain: bool) {
    flags.set(Flag::TurnEndInHand, turn_end_in_hand_card(card));
    flags.set(Flag::Unplayable, unplayable);
    flags.set(Flag::RetainKeyword, retain);
}

struct RowInfo { kind: RowKind, model: ContentId, detail: [ContentId; ID_LANES], parent: Option<usize>, seat: Option<u8>,
    side: Option<Side>, ints: [i32; NUMERIC_LANES], present: u16, alive: bool, pet: bool }

/// Links and Concept hubs of the rows written so far: the native encoder's and the live
/// advisor's relational observations share this pass.
pub(crate) fn emit_links(obs: &mut NativeObsV1) -> Result<()> {
        let view = obs.rows_written();
        let n = view.kind.len();
        let flag = |i: usize, f: Flag| KnownFlags { value: view.flags[i], present: view.flags_present[i] }.get(f) == Some(true);
        let enemy = id(Namespace::Side, Side::Enemy as usize);
        // Seat of each row: the Seat row its owner chain reaches; side from the first creature on it.
        let mut info: Vec<RowInfo> = Vec::with_capacity(n);
        for i in 0..n {
            let (mut seat, mut side, mut at) = (None, None, Some(i));
            for _ in 0..n {
                let Some(row) = at else { break };
                match view.kind[row] {
                    RowKind::Seat => { seat = u8::try_from(view.integers[row][0]).ok(); side.get_or_insert(Side::Player); break; }
                    RowKind::Creature if side.is_none() =>
                        side = Some(if view.detail[row][0] == enemy { Side::Enemy } else { Side::Player }),
                    _ => {}
                }
                at = view.owner[row].index();
            }
            info.push(RowInfo { kind: view.kind[i], model: view.model[i], detail: view.detail[i], parent: view.parent[i].index(),
                seat, side, ints: view.integers[i], present: view.integer_present[i], alive: flag(i, Flag::Alive), pet: flag(i, Flag::Pet) });
        }
        let seat_row = |seat: u8| info.iter().position(|r| r.kind == RowKind::Seat && r.seat == Some(seat));
        let debuff = |model: ContentId| usize::from(model.value).checked_sub(1).and_then(|i| PowerId::ALL.get(i))
            .is_some_and(|&power| power_meta(power).power_type == PowerType::Debuff);

        let mut edges: Vec<(usize, Relation, Target)> = Vec::new();
        let mut hubs: BTreeMap<(u8, Concept), [i32; 2]> = BTreeMap::new();
        for source in 0..n {
            let r = &info[source];
            if !matches!(r.kind, RowKind::Card | RowKind::Relic | RowKind::Potion | RowKind::Power | RowKind::Orb | RowKind::Modifier) { continue; }
            let table = links(r.model);
            if table.is_empty() { continue; }
            let seat = r.seat; let side = r.side.unwrap_or(Side::Player);
            for &(relation, selector) in table {
                let mut hub = |concept: Concept, applies: bool, out: &mut Vec<_>| if let Some(seat) = seat {
                    let counts = hubs.entry((seat, concept)).or_default(); counts[usize::from(!applies)] += 1;
                    out.push((source, relation, Target::Hub(seat, concept)));
                };
                match selector {
                    Selector::Power(power) => {
                        let model = id(Namespace::PowerId, usize::from(power));
                        // Applies: a debuff lands on the opposing side, a buff on the source's own
                        // creature (G:Models/PowerModel.Type); Reads: that power wherever it lives.
                        let opposing = debuff(model);
                        for (creature, c) in info.iter().enumerate() {
                            if c.kind != RowKind::Creature || !c.alive { continue; }
                            if relation == Relation::Applies && !(if opposing { c.side.is_some_and(|s| s != side) }
                                else { c.side == Some(side) && !c.pet && seat.is_none_or(|s| c.seat == Some(s)) }) { continue; }
                            let live = info.iter().position(|p| p.kind == RowKind::Power && p.model == model && p.parent == Some(creature));
                            match live { Some(row) => edges.push((source, relation, Target::Row(row))),
                                None if relation == Relation::Applies => edges.push((source, relation, Target::Row(creature))), None => {} }
                        }
                        hub(Concept::Power(power), relation == Relation::Applies, &mut edges);
                    }
                    Selector::Orb(orb) => {
                        let model = id(Namespace::OrbType, usize::from(orb));
                        for (i, o) in info.iter().enumerate() {
                            if o.kind == RowKind::Orb && o.model == model && o.seat == seat { edges.push((source, relation, Target::Row(i))); }
                        }
                        hub(Concept::Orb(orb), relation == Relation::Applies, &mut edges);
                    }
                    Selector::OrbAll => for (i, o) in info.iter().enumerate() {
                        if o.kind == RowKind::Orb && o.seat == seat && seat.is_some() { edges.push((source, relation, Target::Row(i))); }
                    },
                    Selector::Pet => {
                        for (i, c) in info.iter().enumerate() {
                            if c.kind == RowKind::Creature && c.pet && c.seat == seat && seat.is_some() { edges.push((source, relation, Target::Row(i))); }
                        }
                        hub(Concept::Pet, relation == Relation::Applies, &mut edges);
                    }
                    Selector::Hand(card_type) => for (i, c) in info.iter().enumerate() {
                        if c.kind == RowKind::Card && i != source && c.seat == seat && seat.is_some()
                            && c.detail[3] == id(Namespace::PileKind, PileKind::Hand as usize)
                            && card_type.is_none_or(|t| c.detail[0] == id(Namespace::CardType, usize::from(t))) {
                            edges.push((source, relation, Target::Row(i)));
                        }
                    },
                    Selector::Pile(pile) => for (i, p) in info.iter().enumerate() {
                        if p.kind == RowKind::PileSummary && p.seat == seat && seat.is_some() && p.detail[0] == id(Namespace::PileKind, usize::from(pile)) {
                            edges.push((source, relation, Target::Row(i)));
                        }
                    },
                    Selector::Attackers => for (i, c) in info.iter().enumerate() {
                        if c.kind == RowKind::Creature && c.alive && c.side.is_some_and(|s| s != side)
                            && c.present & (1 << row_fields::creature::INCOMING_DAMAGE) != 0 && c.ints[row_fields::creature::INCOMING_DAMAGE] > 0 {
                            edges.push((source, relation, Target::Row(i)));
                        }
                    },
                    Selector::Reward(kind) => for (i, w) in info.iter().enumerate() {
                        if w.kind == RowKind::Reward && kind.is_none_or(|k| w.detail[0] == id(Namespace::RewardKind, usize::from(k))) {
                            edges.push((source, relation, Target::Row(i)));
                        }
                    },
                }
            }
        }
        // Concept hubs: one per (seat, concept) the seat's models apply or read.
        let mut hub_rows = BTreeMap::new();
        for (&(seat, concept), &[appliers, readers]) in &hubs {
            let Some(parent) = seat_row(seat) else { continue };
            let (model, kind) = match concept {
                Concept::Power(p) => (id(Namespace::PowerId, usize::from(p)), "Power"),
                Concept::Orb(o) => (id(Namespace::OrbType, usize::from(o)), "Orb"),
                Concept::Pet => (ContentId::ABSENT, "Pet"),
            };
            // Live totals: the power's amount on the opposing side and on the seat's own side,
            // the seat's orbs of that type, its living pets.
            let (mut opponents, mut own) = (0i32, 0i32);
            for x in &info {
                match concept {
                    Concept::Power(_) if x.kind == RowKind::Power && x.model == model => {
                        let amount = if x.present & 1 != 0 { x.ints[0] } else { 0 };
                        if x.side == Some(Side::Enemy) { opponents += amount } else if x.seat.is_none_or(|s| s == seat) { own += amount }
                    }
                    Concept::Orb(_) if x.kind == RowKind::Orb && x.model == model && x.seat == Some(seat) => own += 1,
                    Concept::Pet if x.kind == RowKind::Creature && x.pet && x.alive && x.seat == Some(seat) => own += 1,
                    _ => {}
                }
            }
            let seat_handle = RowHandle(parent as u16 + 1);
            let mut row = Row { kind: RowKind::Concept, model, owner: seat_handle, parent: seat_handle, ..Row::default() };
            row.detail[0] = id(Namespace::ConceptKind, Namespace::ConceptKind.registry().unwrap().names.iter().position(|n| *n == kind).unwrap());
            ints(&mut row.numbers, &[(0, opponents), (1, own), (2, appliers), (3, readers)])?;
            hub_rows.insert((seat, concept), NativeEncoder::row(obs, row)?);
        }
        for (source, relation, target) in edges {
            let to = match target { Target::Row(row) => RowHandle(row as u16 + 1), Target::Hub(seat, concept) => match hub_rows.get(&(seat, concept)) { Some(&h) => h, None => continue } };
            obs.push_edge(Edge { from: RowHandle(source as u16 + 1), to, relation })?;
        }
        Ok(())
}
