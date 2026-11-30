use super::{INT_ROW, MAX_SEATS, NUMERIC_LANES, RELATION_TYPES};

/// Column offsets within one decision's integer and float tensors. The host writer,
/// migration remapper and device readers must agree, including the optional team planes.
pub(crate) struct PackedLayout {
    pub edge_i: usize,
    pub direct_i: usize,
    pub csr_i: usize,
    pub link_i: usize,
    pub link_csr_i: usize,
    pub fan_i: usize,
    pub int_width: usize,
    pub edge_f: usize,
    pub ratio_f: usize,
    pub pool_f: usize,
    pub link_f: usize,
    pub fan_f: usize,
    pub float_width: usize,
}

impl PackedLayout {
    pub(super) fn new(r: usize, k: usize, e: usize, le: usize, fo: usize, team: bool) -> Self {
        let n = r + k;
        // Two row pointer tables and one relation-type table, then their edge indices.
        let csr_width = |edges| 2 * (r + 2) + RELATION_TYPES + 1 + 3 * edges;
        let edge_i = n * INT_ROW + k * if team { 4 } else { 3 };
        let direct_i = edge_i + 3 * e;
        let csr_i = direct_i + 2 + k;
        let link_i = csr_i + csr_width(e);
        let link_csr_i = link_i + 3 * le;
        let fan_i = link_csr_i + csr_width(le);
        let int_width = fan_i + 2 * fo;

        let edge_f = n * NUMERIC_LANES + r + if team { MAX_SEATS * r } else { 0 };
        let ratio_f = edge_f + e;
        let pool_f = ratio_f + (r + 1) * 4;
        let link_f = pool_f + 3 * r;
        let fan_f = link_f + le;
        let float_width = fan_f + fo;

        Self { edge_i, direct_i, csr_i, link_i, link_csr_i, fan_i, int_width,
            edge_f, ratio_f, pool_f, link_f, fan_f, float_width }
    }
}
