use crate::{
    house::{House, paintable::Paintable},
    inspect::selection::Selection,
    installations::{electrics, isolation::RunId},
};

// why: a fixture can be clicked only if this finds something, so its page always has content
pub(crate) fn of_fixture(number: usize, house: &House) -> Vec<RunId> {
    if house.fixtures.get(number).is_none() {
        return Vec::new();
    }
    let routes = electrics::routes_to(Paintable::Fixture(number), house);
    let circuits = routes.iter().map(|route| RunId::Circuit(route.number));
    let plumbing = house.plumbing.as_ref();
    let pipes = plumbing
        .filter(|plumbing| plumbing.supplies(number))
        .map(|_| RunId::Fixture(number));
    circuits.chain(pipes).collect()
}

pub(crate) fn of_selected(selection: Selection, house: &House) -> Vec<RunId> {
    if let Some(Paintable::Fixture(number)) = selection.0 {
        of_fixture(number, house)
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn every_fixture_with_water_or_a_circuit_has_runs_and_a_name() {
        for house in house::all() {
            let mut with_both = 0;
            for number in 0..house.fixtures.len() {
                let runs = of_fixture(number, &house);
                let has_water = house.fixtures[number].water_use().is_some();
                assert_eq!(runs.contains(&RunId::Fixture(number)), has_water);
                let name = Paintable::Fixture(number).name(&house);
                assert!(runs.is_empty() || name.is_some(), "{number}");
                with_both += usize::from(has_water && runs.len() > 1);
            }
            assert_eq!(with_both, 1, "only the washing machine has both");
            assert_eq!(of_fixture(house.fixtures.len(), &house), []);
        }
    }

    #[test]
    fn a_house_without_water_has_no_runs_of_pipes() {
        let mut house = house::askersund();
        house.plumbing = None;
        for number in 0..house.fixtures.len() {
            let runs = of_fixture(number, &house);
            assert!(!runs.contains(&RunId::Fixture(number)));
        }
    }
}
