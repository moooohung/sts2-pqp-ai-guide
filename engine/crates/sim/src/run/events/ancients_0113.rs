//! AncientEventModel.GetOptionsFromThreePools (0.113.0).
use crate::rng::Rng;

pub(crate) fn three_pools<T: Clone + PartialEq>(
    rng: &mut Rng,
    pools: [&[T]; 3],
    allowed: impl Fn(&T) -> bool,
) -> Vec<T> {
    let choose = |rng: &mut Rng, pool: &[T]| {
        let candidates: Vec<_> = pool.iter().filter(|item| allowed(item)).collect();
        if candidates.is_empty() { None }
        else { Some(candidates[rng.choice_index(candidates.len())].clone()) }
    };
    let mut selected: Vec<T> = pools.iter().filter_map(|pool| choose(rng, pool)).collect();
    if selected.len() < 3 {
        let mut remaining: Vec<T> = pools.into_iter().flatten().cloned().collect();
        for item in &selected {
            if let Some(index) = remaining.iter().position(|other| other == item) {
                remaining.remove(index);
            }
        }
        while selected.len() < 3 {
            let Some(item) = choose(rng, &remaining) else { break };
            let index = remaining.iter().position(|other| *other == item).unwrap();
            remaining.remove(index);
            selected.push(item);
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banned_and_empty_pools_fill_without_reusing_selected_objects() {
        let mut rng = Rng::new(1);
        let before = rng.counter;
        let picked = three_pools(&mut rng, [&[0][..], &[], &[1, 2]], |id| *id != 0);
        assert_eq!(picked.len(), 2);
        assert!(picked.contains(&1) && picked.contains(&2));
        assert_eq!(rng.counter - before, 2);
        let before = rng.counter;
        assert!(three_pools(&mut rng, [&[0][..], &[], &[]], |_| false).is_empty());
        assert_eq!(rng.counter, before);
    }
}
