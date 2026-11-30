use super::*;
use crate::pile_stream::PileStream;
use core::cmp::Ordering;
use sts2_sim::card_preview::CardPreviewVar;

fn public_card_cmp(a: &Card, b: &Card) -> Ordering {
    a.enchantments.as_slice().cmp(b.enchantments.as_slice())
        .then_with(|| a.vars.iter().map(|(key, value)| (key.index(), value))
            .cmp(b.vars.iter().map(|(key, value)| (key.index(), value))))
        .then_with(|| a.tags.cmp(&b.tags))
        .then_with(|| (a.cv.affliction.map(|v| v as u8), a.observation_affliction_amount())
            .cmp(&(b.cv.affliction.map(|v| v as u8), b.observation_affliction_amount())))
}

fn public_row_cmp(a: &Row, b: &Row) -> Ordering {
    let key = |r: &Row| (r.model.value, r.detail.map(|id| (id.namespace as u16, id.value)),
        r.flags.present, r.flags.value, r.numbers.integer_present, r.numbers.integers);
    key(a).cmp(&key(b))
        .then_with(|| a.numbers.float_present.cmp(&b.numbers.float_present))
        .then_with(|| a.numbers.floats.map(f32::to_bits).cmp(&b.numbers.floats.map(f32::to_bits)))
}

fn public_preview_cmp(a: &[CardPreviewVar], b: &[CardPreviewVar]) -> Ordering {
    a.iter().map(|v| (v.name, v.value, v.enchanted))
        .cmp(b.iter().map(|v| (v.name, v.value, v.enchanted)))
}

pub(super) trait RowWriter {
    fn push_row(&mut self, row: Row) -> Result<RowHandle>;
    fn push_edge(&mut self, edge: Edge) -> Result<()>;
}
impl RowWriter for NativeObsV2 {
    fn push_row(&mut self, row: Row) -> Result<RowHandle> { Ok(NativeObsV2::push_row(self, row)?) }
    fn push_edge(&mut self, edge: Edge) -> Result<()> { Ok(NativeObsV2::push_edge(self, edge)?) }
}

struct GroupWriter<'a> {
    stream: &'a mut PileStream,
    row_start: usize,
    multiplicity: u32,
}
impl RowWriter for GroupWriter<'_> {
    fn push_row(&mut self, mut row: Row) -> Result<RowHandle> {
        row.numbers.validate(ROW_FIELDS[row.kind as usize])?;
        row.flags.validate()?;
        if !row.model.is_valid() || row.detail.iter().any(|id| !id.is_valid()) {
            return Err(ContractError::InvalidContentId.into());
        }
        row.multiplicity = self.multiplicity;
        if matches!(row.kind, RowKind::CardPreview | RowKind::EffectParameter) {
            row.legacy_role = LegacyRowRole::V2Only;
        }
        self.stream.rows.push(row);
        let local = self.stream.rows.len() - self.row_start;
        Ok(RowHandle(u16::try_from(usize::from(PILE_LOCAL_BASE) + local)
            .map_err(|_| ContractError::InvalidHandle)?))
    }
    fn push_edge(&mut self, edge: Edge) -> Result<()> { self.stream.edges.push(edge); Ok(()) }
}

/// Room kept for descriptor links when inlining pile groups (real states use a few hundred).
const LINK_ROW_RESERVE: usize = 256;
const LINK_EDGE_RESERVE: usize = 4096;

impl NativeEncoder {
    pub(super) fn combat_pile(&mut self, obs: &mut NativeObsV1, c: &Combat, owner: usize,
        pile: PileKind, cards: &[KRef], deferred: &mut PileStream) -> Result<()> {
        let seat = self.seat_rows[owner];
        let summary = self.pile_summary(obs, seat, pile, cards.iter().map(|&k|
            c.modified_card_cost_readonly(owner as u8, k).map(|cost| (&c.cards[usize::from(k)], cost))
                .map_err(EncodeError::Gameplay)), 0, 0)?;
        if cards.len() > self.order.len() {
            self.order.resize(cards.len(), 0); self.card_keys.resize(cards.len(), Row::default());
            self.preview_keys.resize_with(cards.len(), Vec::new);
        }
        if pile == PileKind::Hand {
            for (at, &k) in cards.iter().enumerate() {
                let handle = self.card(obs, &c.cards[usize::from(k)], seat, seat, pile, Some(at), Some((c, k)))?;
                self.remember(arena_key(k), handle)?;
                if !self.legacy_mode { obs.push_edge(Edge { from: summary, to: handle, relation: Relation::Member })?; }
            }
            return Ok(());
        }
        for (at, &k) in cards.iter().enumerate() {
            self.order[at] = at;
            self.preview_keys[at].clear();
            if !self.legacy_mode {
                c.card_preview_into(k, None, &mut self.preview_keys[at]).map_err(EncodeError::Gameplay)?;
            }
            self.card_keys[at] = self.card_row(&c.cards[usize::from(k)], seat, seat, pile, None,
                Some((c, k)), &self.preview_keys[at])?;
        }
        let compare = |&a: &usize, &b: &usize| public_row_cmp(&self.card_keys[a], &self.card_keys[b])
            .then_with(|| public_card_cmp(&c.cards[usize::from(cards[a])], &c.cards[usize::from(cards[b])]))
            .then_with(|| public_preview_cmp(&self.preview_keys[a], &self.preview_keys[b]));
        self.order[..cards.len()].sort_unstable_by(compare);
        if self.legacy_mode {
            for at in 0..cards.len() {
                let i = self.order[at]; let k = cards[i];
                let handle = self.card_from_row(obs, &c.cards[usize::from(k)], self.card_keys[i])?;
                self.remember(arena_key(k), handle)?;
            }
        } else if !obs.checking_binding() {
            for group in self.order[..cards.len()].chunk_by(|a, b| compare(a, b).is_eq()) {
                let i = group[0]; let k = cards[i];
                self.deferred_card(deferred, &c.cards[usize::from(k)], self.card_keys[i], &self.preview_keys[i],
                    c.card_preview_x(k), summary, u32::try_from(group.len()).map_err(|_| ContractError::InvalidNumericField)?)?;
            }
        }
        Ok(())
    }

    pub(super) fn deferred_card(&self, stream: &mut PileStream, card: &Card, row: Row,
        preview: &[sts2_sim::card_preview::CardPreviewVar], x: (Option<i32>, Option<i32>),
        summary: RowHandle, multiplicity: u32) -> Result<()> {
        let row_start = stream.rows.len(); let edge_start = stream.edges.len();
        let mut writer = GroupWriter { stream, row_start, multiplicity };
        let root = self.card_from_row(&mut writer, card, row)?;
        self.display_variables(&mut writer, card.id, root, row.owner, None, preview, x)?;
        writer.push_edge(Edge { from: summary, to: root, relation: Relation::Member })?;
        let row_len = writer.stream.rows.len() - row_start;
        let edge_len = writer.stream.edges.len() - edge_start;
        writer.stream.groups.push(PileGroupSpan { pile: summary, row_start, row_len,
            edge_start, edge_len, multiplicity });
        Ok(())
    }

    pub(super) fn finish(&mut self, obs: &mut NativeObsV1, status: DecisionStatus) -> Result<()> {
        if !obs.checking_binding() {
            // Descriptor links and hubs come after the inlined pile groups; keep room for them so
            // an oversized pile streams instead of crowding the links out.
            let (row_cap, edge_cap) = if self.legacy_mode { (STATE_CAPACITY, EDGE_CAPACITY) }
                else { (STATE_CAPACITY - LINK_ROW_RESERVE, EDGE_CAPACITY - LINK_EDGE_RESERVE) };
            for group in &self.deferred_piles.groups {
                let (rows, _, edges, _) = obs.lengths();
                if !self.team && rows + group.row_len <= row_cap && edges + group.edge_len <= edge_cap {
                    let route = |handle: RowHandle| if handle.0 > PILE_LOCAL_BASE {
                        RowHandle((rows + usize::from(handle.0 - PILE_LOCAL_BASE)) as u16)
                    } else { handle };
                    for source in &self.deferred_piles.rows[group.row_start..group.row_start + group.row_len] {
                        let mut row = *source; row.owner = route(row.owner); row.parent = route(row.parent);
                        obs.push_row(row)?;
                    }
                    for edge in &self.deferred_piles.edges[group.edge_start..group.edge_start + group.edge_len] {
                        obs.push_edge(Edge { from: route(edge.from), to: route(edge.to), relation: edge.relation })?;
                    }
                } else {
                    obs.streamed_piles.append(StreamedPilesView {
                        groups: core::slice::from_ref(group),
                        rows: &self.deferred_piles.rows,
                        edges: &self.deferred_piles.edges,
                    });
                }
            }
            // Links read the encoded rows and never change candidate handles, so a
            // binding check (which skips them, like the deferred piles) stays exact.
            if !self.legacy_mode { super::emit_links(obs)?; }
        }
        obs.finish(status)?;
        Ok(())
    }

    pub(super) fn publish_legacy(obs: &mut NativeObsV1, old: Box<NativeObsV1>, result: Result<()>) -> Result<()> {
        match result {
            Ok(()) => obs.attach_legacy(old)?,
            Err(EncodeError::Contract(ContractError::Capacity { buffer: BufferKind::Rows | BufferKind::Edges, .. })) => {
                // There was no V1 observation for this state. Retain its scratch
                // allocation, not a fabricated or truncated old-path snapshot.
                obs.legacy = Some(old);
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }
}
