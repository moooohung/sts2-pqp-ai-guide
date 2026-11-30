use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum ActionSupport { Original, Policy }

impl ActionSupport {
    fn includes(self, v: &ObservationView<'_>, i: usize) -> bool {
        let c = v.candidates;
        if !c.sampleable(i, v.candidate_len) { return false; }
        if matches!(self, Self::Original) { return true; }
        if original_fault_candidate(v, i) { return false; }
        if c.action[i] != ActionKind::Choose { return true; }
        let Some(option) = c.target[i].index().filter(|&n| n < v.state_len && v.rows.kind[n] == RowKind::ChoiceOption)
            else { return true };
        let Some(choice) = v.rows.parent[option].index().filter(|&n| n < v.state_len && v.rows.kind[n] == RowKind::Choice)
            else { return true };
        let selected = KnownFlags { value: c.flags[i], present: c.flags_present[i] }.get(Flag::Selected);
        let single = KnownFlags { value: v.rows.flags[choice], present: v.rows.flags_present[choice] }.get(Flag::SingleSelect);
        !(single == Some(false) && selected == Some(true))
    }
}

pub(super) fn feature_ids(kind: ContentId, model: ContentId, detail: &[ContentId; ID_LANES]) -> [ContentId; ID_LANES + 2] {
    let mut ids = [ContentId::ABSENT; ID_LANES + 2];
    ids[0] = kind;
    ids[1] = model;
    ids[2..].copy_from_slice(detail);
    ids
}

fn seat_handle(v: &ObservationView<'_>, actor: u8) -> usize {
    (0..v.state_len).find(|&i| v.rows.kind[i] == RowKind::Seat && v.rows.integer_present[i] & 1 != 0
        && v.rows.integers[i][0] == i32::from(actor)).map_or(0, |i| i + 1)
}

fn row_owners(v: &ObservationView<'_>) -> Result<Vec<u8>, String> {
    let mut owners = Vec::new();
    if v.scope != DecisionScope::TeamCombat { return Ok(owners); }
    for i in 0..v.state_len {
        let mut owner = Some(i);
        let mut seat = 0;
        while let Some(row) = owner {
            if v.rows.kind[row] == RowKind::Seat {
                let absolute = v.rows.integers[row][0];
                if !(0..MAX_SEATS as i32).contains(&absolute) { return Err("invalid team row owner".into()); }
                seat = absolute as u8 + 1;
                break;
            }
            owner = v.rows.owner[row].index();
        }
        owners.push(seat);
    }
    Ok(owners)
}

struct Graph { relations: Vec<[usize; 3]>, links: Vec<[usize; 3]> }

fn row_graph(v: &ObservationView<'_>) -> Result<Graph, String> {
    let (mut relations, mut links) = (BTreeSet::new(), BTreeSet::new());
    let fresh = |handle: usize| handle.checked_sub(1).filter(|&row| row < v.state_len)
        .is_some_and(|row| FRESH_ROWS[v.rows.kind[row] as usize]);
    let mut add = |edge: [usize; 3]| {
        if edge[2] >= LINK_RELATIONS_FROM as usize || fresh(edge[0]) || fresh(edge[1]) { links.insert(edge); }
        else { relations.insert(edge); }
    };
    for row in 0..v.state_len {
        for (handle, kind) in [(v.rows.parent[row], Relation::Parent), (v.rows.owner[row], Relation::Owner)] {
            if handle != RowHandle::ABSENT { add([row + 1, handle.0 as usize, kind.wire_id() as usize]); }
        }
    }
    for edge in v.edges { add([edge.from.0 as usize, edge.to.0 as usize, edge.relation.wire_id() as usize]); }
    if relations.iter().chain(&links).any(|&[from, to, kind]| from == 0 || to == 0 ||
        from > v.state_len || to > v.state_len || kind == 0 || kind > Relation::COUNT) {
        return Err("invalid policy relation".into());
    }
    Ok(Graph { relations: relations.into_iter().collect(), links: links.into_iter().collect() })
}

fn direct_context(v: &ObservationView<'_>) -> DirectContext {
    let mut ratios = vec![[0.; 4]; v.state_len + 1];
    for i in 0..v.state_len {
        if v.rows.kind[i] != RowKind::Seat { continue; }
        for (out, num, den) in [(0, 2, 3), (2, 5, 6)] {
            let mask = (1 << num) | (1 << den);
            if v.rows.integer_present[i] & mask == mask && v.rows.integers[i][den] > 0 {
                ratios[i+1][out] = v.rows.integers[i][num] as f32 / v.rows.integers[i][den] as f32;
                ratios[i+1][out+1] = 1.;
            }
        }
    }
    DirectContext { global: (0..v.state_len).find(|&i| v.rows.kind[i] == RowKind::Global).map_or(0, |i| i+1),
        value_seat: seat_handle(v, v.decision.actor), seats: Vec::new(), ratios }
}

impl NativeDecision {
    /// Policy choices are monotone within a multi-select screen. Undo clicks
    /// edit UI state but add no final subset/order unreachable by selecting
    /// those cards directly. Keep original engine legality separately below.
    pub fn from_view(v: ObservationView<'_>) -> Result<Self, String> { Self::pack_view(v, ActionSupport::Policy) }

    /// Full original support for legal-action parity; never apply policy-only
    /// cycle prevention to the oracle's legal-action comparison.
    pub fn from_original_view(v: ObservationView<'_>) -> Result<Self, String> { Self::pack_view(v, ActionSupport::Original) }

    /// State-only input for a critic target, never a policy decision.
    pub fn from_value_view(v: ObservationView<'_>) -> Result<Self, String> {
        v.identity.validate().map_err(|e| format!("{e:?}"))?;
        if !matches!(v.status, DecisionStatus::Actionable | DecisionStatus::Waiting) {
            return Err("invalid critic observation status".into());
        }
        Self::pack_state(&v)
    }

    fn pack_view(v: ObservationView<'_>, support: ActionSupport) -> Result<Self, String> {
        v.identity.validate().map_err(|e| format!("{e:?}"))?;
        if v.status != DecisionStatus::Actionable { return Err("not an actionable observation".into()); }
        let mut out = Self::pack_state(&v)?;
        out.pack_actions(&v, support);
        if out.slots.is_empty() { return Err("empty actionable observation".into()); }
        if out.projection.as_ref().is_some_and(|old| old.slots != out.slots) {
            return Err("legacy projection policy support differs from V2".into());
        }
        Ok(out)
    }

    fn pack_state(v: &ObservationView<'_>) -> Result<Self, String> {
        let r = v.rows;
        let rows: Vec<_> = (0..v.state_len).map(|i| {
            let kind = ContentId { namespace: Namespace::RowKind, value: r.kind[i] as u16 };
            Features::new(feature_ids(kind, r.model[i], &r.detail[i]), &r.integers[i], &r.floats[i],
                r.integer_present[i], r.float_present[i], r.flags[i], r.flags_present[i])
        }).collect();
        if rows.is_empty() { return Err("empty critic state".into()); }
        let owners = row_owners(v)?;
        let Graph { relations, links } = row_graph(v)?;
        let direct = direct_context(v);
        #[cfg(not(feature="obs-v2"))]
        let legacy = v2::legacy_members(&rows, r.parent);
        #[cfg(feature="obs-v2")]
        let legacy = rows.iter().zip(r.legacy_role).map(|(row, role)| row.legacy_row() && *role == LegacyRowRole::Shared).collect();
        #[cfg(feature="obs-v2")]
        let projection = v.legacy.map(|old| Self::pack_state(&Self::projection_view(old, v.identity))).transpose()?.map(Box::new);
        #[cfg(not(feature="obs-v2"))]
        let projection = None;
        #[cfg(feature="obs-v2")]
        let multiplicity = {
            if r.multiplicity.contains(&0) { return Err("zero row multiplicity".into()); }
            r.multiplicity.to_vec()
        };
        #[cfg(not(feature="obs-v2"))]
        let multiplicity = Vec::new();
        let mut out = Self { rows, candidates: vec![], sources: vec![], targets: vec![], slots: vec![], actors: vec![], owners,
            relations, links, direct, groups: v2::summary_groups(v), legacy, projection, multiplicity,
            pool_multiplicity: vec![], message_multiplicity: vec![], degree: vec![], totals: None, streamed: None };
        #[cfg(feature="obs-v2")]
        {
            out.exclude_choice_pile_details(v);
            streams::pack(&mut out,v)?;
        }
        Ok(out)
    }

    #[cfg(feature="obs-v2")]
    pub(super) fn projection_view(old: LegacyObservationView<'_>, identity: ManifestIdentity) -> ObservationView<'_> {
        ObservationView { decision: old.decision, scope: old.scope, identity, status: old.status,
            state_len: old.state_len, candidate_len: old.candidate_len, rows: old.rows,
            candidates: old.candidates, edges: old.edges, legacy: None, streamed_piles: Default::default() }
    }

    fn pack_actions(&mut self, v: &ObservationView<'_>, support: ActionSupport) {
        let c = v.candidates;
        for i in (0..v.candidate_len).filter(|&i| support.includes(v, i)) {
            let kind = ContentId { namespace: Namespace::ActionKind, value: c.action[i] as u16 };
            self.candidates.push(Features::new(feature_ids(kind, c.model[i], &c.detail[i]), &c.integers[i], &c.floats[i],
                c.integer_present[i], c.float_present[i], c.flags[i], c.flags_present[i]));
            self.sources.push(c.source[i].0 as usize);
            self.targets.push(c.target[i].0 as usize);
            self.slots.push(i as i32);
            self.direct.seats.push(seat_handle(v, c.actor[i]));
            if v.scope == DecisionScope::TeamCombat { self.actors.push(c.actor[i] + 1); }
        }
        #[cfg(feature="obs-v2")]
        if let Some(old) = v.legacy {
            self.projection.as_mut().unwrap().pack_actions(&Self::projection_view(old, v.identity), support);
        }
    }
}
