//! Entry point used by the Fool arrow listener walk.
use super::{catalog, Combat};
use crate::fool::runtime::ArrowEvent;

pub(crate) fn arrow_event(c: &mut Combat, index: usize, event: ArrowEvent) {
    (catalog::get(c.run.relics[index].id).arrow)(c, index, event);
}
