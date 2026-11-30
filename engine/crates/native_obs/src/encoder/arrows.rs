//! The Fool's arrows (0.114.0): Entities/FoolArrows/{ArrowSlot,ArrowStatus}.cs,
//! Entities/Players/PlayerCombatState.cs, Models/Powers/ImpaledPower.cs.
use super::*;

/// One `PlayerCombatState.Arrows` slot. `status` is the `ArrowStatus` ordinal
/// (Retrieved, Away: schema `arrow_statuses`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArrowSlotObs { pub status: usize }

impl NativeEncoder {
    /// One Arrow row per slot under its owner's Seat, in slot order.
    pub(super) fn arrows(obs: &mut impl RowWriter, seat: RowHandle, slots: &[ArrowSlotObs]) -> Result<Vec<RowHandle>> {
        slots.iter().enumerate().map(|(order, slot)| {
            let status = ContentId::from_index(Namespace::ArrowStatus, slot.status)
                .ok_or(EncodeError::InvalidState("arrow status outside ArrowStatus"))?;
            let mut row = Row { kind: RowKind::Arrow, model: status, owner: seat, parent: seat, ..Row::default() };
            row.detail[0] = status;
            ints(&mut row.numbers, &[(row_fields::arrow::ORDER, as_i32(order)?)])?;
            Self::row(obs, row)
        }).collect()
    }
    /// `ImpaledPower.Arrows`: an Impales link from each held slot of the applier to its power row.
    pub(super) fn impales(obs: &mut impl RowWriter, power: RowHandle, arrows: &[RowHandle], held: &[usize]) -> Result<()> {
        for &slot in held {
            let arrow = *arrows.get(slot).ok_or(EncodeError::InvalidState("impaling arrow outside its applier's slots"))?;
            obs.push_edge(Edge { from: arrow, to: power, relation: Relation::Impales })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_arrow_slot_is_an_ordered_seat_row_and_impaled_links_its_arrows() {
        let mut obs = NativeObsV1::new();
        obs.clear(DecisionId::default());
        let seat = obs.push_row(Row { kind: RowKind::Seat, ..Row::default() }).unwrap();
        let power = obs.push_row(Row { kind: RowKind::Power, ..Row::default() }).unwrap();
        let slots = [ArrowSlotObs { status: 0 }, ArrowSlotObs { status: 1 }, ArrowSlotObs { status: 1 }];
        let arrows = NativeEncoder::arrows(&mut obs, seat, &slots).unwrap();
        NativeEncoder::impales(&mut obs, power, &arrows, &[1]).unwrap();
        assert!(NativeEncoder::impales(&mut obs, power, &arrows, &[3]).is_err());
        assert!(NativeEncoder::arrows(&mut obs, seat, &[ArrowSlotObs { status: 2 }]).is_err(),
            "0.114.0 ArrowStatus has no third state");
        let names = Namespace::ArrowStatus.registry().unwrap().names;
        assert_eq!(names, ["Retrieved", "Away"]);
        obs.finish(DecisionStatus::Waiting).unwrap();
        let v = obs.view().unwrap();
        for (order, &arrow) in arrows.iter().enumerate() {
            let i = arrow.index().unwrap();
            assert_eq!(v.rows.kind[i], RowKind::Arrow);
            assert_eq!((v.rows.parent[i], v.rows.owner[i]), (seat, seat));
            assert_eq!(v.rows.detail[i][0], ContentId::from_index(Namespace::ArrowStatus, slots[order].status).unwrap());
            assert_eq!(v.rows.integers[i][0], order as i32);
            assert_eq!(v.rows.flags_present[i], 0);
        }
        let links: Vec<_> = v.edges.iter().filter(|e| e.relation == Relation::Impales).map(|e| (e.from, e.to)).collect();
        assert_eq!(links, [(arrows[1], power)]);
        assert!(Relation::Impales.wire_id() >= LINK_RELATIONS_FROM, "Impales is aggregated with the gated links");
    }
}
