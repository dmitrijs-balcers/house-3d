use crate::{
    house::{
        House,
        paintable::{Finish, Installation, Paintable},
        slab::Slab,
    },
    inspect::selection::Selection,
    installations::electrics,
    view::camera::View,
};
use std::collections::HashMap;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Exposure {
    // why: how deep the concrete is clear, by the number of the slab
    pub(crate) opened_slabs: HashMap<usize, f32>,
    pub(crate) are_floors_hidden: bool,
    pub(crate) are_rooms_uncovered: bool,
    pub(crate) is_scenery_hidden: bool,
}

impl Exposure {
    pub(crate) fn of(
        selection: &Selection,
        is_drawn: impl Fn(Installation) -> bool,
        house: &House,
        view: View,
    ) -> Self {
        let shows_heating = house.floor_heating.is_some() && is_drawn(Installation::HeatPump);
        let plumbing = (house.plumbing.as_ref()).filter(|_| is_drawn(Installation::Plumbing));
        let shows_ducts = house.ventilation.is_some() && is_drawn(Installation::Ventilation);
        let layered_slab = selected_slab_with_layers(selection, house, view);
        let clear_depth = |slab: &Slab| {
            let for_heating = slab.heating_pipe_depth().filter(|_| shows_heating);
            let for_plumbing = plumbing.and_then(|plumbing| plumbing.clear_depth(slab));
            for_heating.into_iter().chain(for_plumbing).reduce(f32::max)
        };
        let slabs = house.slabs.iter().enumerate();
        Self {
            opened_slabs: slabs
                .filter(|(number, _)| layered_slab != Some(*number))
                .filter_map(|(number, slab)| Some((number, clear_depth(slab)?)))
                .collect(),
            are_floors_hidden: shows_heating || plumbing.is_some(),
            // why: a plan shows no roofs, so nothing covers the rooms there
            are_rooms_uncovered: view == View::Orbit
                && (plumbing.is_some()
                    || shows_ducts
                    || has_shown_cables(selection, is_drawn, house)),
            // why: the house stands on its slabs and the lawn covers them
            is_scenery_hidden: layered_slab.is_some(),
        }
    }

    pub(crate) fn hides(&self, part: Paintable, is_roof_part: bool) -> bool {
        match part {
            Paintable::Floor(_) => self.are_floors_hidden,
            Paintable::Slab(number) => self.opened_slabs.contains_key(&number),
            Paintable::Finish(Finish::FlatRoof) => false,
            Paintable::Wall(_)
            | Paintable::Lining(_)
            | Paintable::Finish(_)
            | Paintable::Installation(_)
            | Paintable::Fixture(_) => is_roof_part && self.are_rooms_uncovered,
        }
    }
}

fn selected_slab_with_layers(selection: &Selection, house: &House, view: View) -> Option<usize> {
    if view == View::Plan {
        return None;
    }
    let mut slabs = house.slabs.iter().enumerate();
    slabs.find_map(|(number, slab)| {
        let is_selected = selection.0 == Some(Paintable::Slab(number));
        (is_selected && !slab.layers.is_empty()).then_some(number)
    })
}

fn has_shown_cables(
    selection: &Selection,
    is_drawn: impl Fn(Installation) -> bool,
    house: &House,
) -> bool {
    let selected_fixture = (selection.0).filter(|part| matches!(part, Paintable::Fixture(_)));
    let drawn = [Installation::Electrics, Installation::HeatPump]
        .into_iter()
        .filter(|installation| is_drawn(*installation))
        .map(Paintable::Installation);
    drawn
        .chain(selected_fixture)
        .any(|part| !electrics::routes_to(part, house).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    const INSTALLATIONS: [Installation; 4] = [
        Installation::HeatPump,
        Installation::Ventilation,
        Installation::Plumbing,
        Installation::Electrics,
    ];
    const HEATING_DEPTH_METERS: f32 = 0.06;
    const PLUMBING_DEPTH_METERS: f32 = 0.19;

    fn exposure(
        selected: Option<Paintable>,
        drawn: &[Installation],
        house: &House,
        view: View,
    ) -> Exposure {
        let is_drawn = |installation| drawn.contains(&installation);
        Exposure::of(&Selection(selected), is_drawn, house, view)
    }

    fn expected_depth(installation: Installation) -> Option<f32> {
        match installation {
            Installation::HeatPump => Some(HEATING_DEPTH_METERS),
            Installation::Plumbing => Some(PLUMBING_DEPTH_METERS),
            Installation::Ventilation | Installation::Electrics => None,
        }
    }

    #[test]
    fn nothing_is_open_while_nothing_is_drawn() {
        for house in house::all() {
            for view in [View::Orbit, View::Plan] {
                assert_eq!(exposure(None, &[], &house, view), Exposure::default());
            }
        }
    }

    #[test]
    fn every_pair_of_installations_opens_what_either_needs_and_the_deeper_opening_wins() {
        for house in house::all() {
            for first in INSTALLATIONS {
                for second in INSTALLATIONS {
                    let depths = [first, second].map(expected_depth);
                    let deepest = depths.into_iter().flatten().reduce(f32::max);
                    let expected = Exposure {
                        opened_slabs: deepest.map(|depth| (0, depth)).into_iter().collect(),
                        are_floors_hidden: deepest.is_some(),
                        are_rooms_uncovered: true,
                        is_scenery_hidden: false,
                    };
                    let pair = exposure(None, &[first, second], &house, View::Orbit);
                    assert_eq!(pair, expected, "{}: {first:?}, {second:?}", house.name);
                }
            }
        }
    }

    #[test]
    fn layers_of_the_selected_slab_win_over_an_opening() {
        let both = [Installation::HeatPump, Installation::Plumbing];
        for house in house::all() {
            let foundation = Some(Paintable::Slab(0));
            let selected = exposure(foundation, &both, &house, View::Orbit);
            assert!(selected.opened_slabs.is_empty(), "{selected:?}");
            assert!(selected.is_scenery_hidden);
            let other = exposure(Some(Paintable::Slab(1)), &both, &house, View::Orbit);
            assert_eq!(other.opened_slabs, [(0, PLUMBING_DEPTH_METERS)].into());
            assert!(other.is_scenery_hidden);
        }
    }

    #[test]
    fn a_selected_slab_without_shown_layers_stays_open() {
        let drawn = [Installation::Plumbing];
        let foundation = Some(Paintable::Slab(0));
        let mut house = house::askersund();
        let in_plan = exposure(foundation, &drawn, &house, View::Plan);
        house.slabs[0].layers.clear();
        let without_layers = exposure(foundation, &drawn, &house, View::Orbit);
        for exposure in [in_plan, without_layers] {
            assert_eq!(exposure.opened_slabs, [(0, PLUMBING_DEPTH_METERS)].into());
            assert!(!exposure.is_scenery_hidden);
        }
    }

    #[test]
    fn plan_opens_slabs_but_has_no_roofs_to_hide() {
        for house in house::all() {
            for drawn in INSTALLATIONS {
                let depth = expected_depth(drawn);
                let expected = Exposure {
                    opened_slabs: depth.map(|depth| (0, depth)).into_iter().collect(),
                    are_floors_hidden: depth.is_some(),
                    are_rooms_uncovered: false,
                    is_scenery_hidden: false,
                };
                assert_eq!(exposure(None, &[drawn], &house, View::Plan), expected);
            }
        }
    }

    #[test]
    fn a_selected_fixture_uncovers_rooms_only_for_its_cables() {
        let house = house::askersund();
        for (number, _) in house.fixtures.iter().enumerate() {
            let part = Paintable::Fixture(number);
            let expected = Exposure {
                are_rooms_uncovered: !electrics::routes_to(part, &house).is_empty(),
                ..Exposure::default()
            };
            assert_eq!(exposure(Some(part), &[], &house, View::Orbit), expected);
        }
    }

    #[test]
    fn stale_numbers_open_nothing() {
        let house = house::askersund();
        for part in [
            Paintable::Wall(usize::MAX),
            Paintable::Lining(usize::MAX),
            Paintable::Floor(usize::MAX),
            Paintable::Slab(house.slabs.len()),
            Paintable::Fixture(house.fixtures.len()),
        ] {
            let stale = exposure(Some(part), &[], &house, View::Orbit);
            assert_eq!(stale, Exposure::default(), "{part:?}");
        }
    }

    #[test]
    fn installations_that_a_house_lacks_open_nothing() {
        let mut house = house::askersund();
        house.heat_pump = None;
        house.floor_heating = None;
        house.ventilation = None;
        house.plumbing = None;
        house.electrics = None;
        assert_eq!(
            exposure(None, &INSTALLATIONS, &house, View::Orbit),
            Exposure::default()
        );
    }

    #[test]
    fn uncovered_rooms_lose_what_is_above_them_but_keep_walls_and_the_flat_roof() {
        let uncovered = Exposure {
            are_rooms_uncovered: true,
            ..Exposure::default()
        };
        for (part, is_roof_part, expected) in [
            (Paintable::Finish(Finish::Roof), true, true),
            (Paintable::Finish(Finish::Ceiling), true, true),
            (Paintable::Finish(Finish::FlatRoof), true, false),
            (Paintable::Wall(0), true, true),
            (Paintable::Wall(0), false, false),
            (Paintable::Floor(0), false, false),
            (Paintable::Slab(0), false, false),
        ] {
            assert_eq!(uncovered.hides(part, is_roof_part), expected, "{part:?}");
            assert!(!Exposure::default().hides(part, is_roof_part), "{part:?}");
        }
    }

    #[test]
    fn only_opened_slabs_and_hidden_floors_go() {
        let opened = Exposure {
            opened_slabs: [(1, PLUMBING_DEPTH_METERS)].into(),
            are_floors_hidden: true,
            ..Exposure::default()
        };
        assert!(opened.hides(Paintable::Slab(1), false));
        assert!(!opened.hides(Paintable::Slab(0), false));
        assert!(opened.hides(Paintable::Floor(0), false));
        assert!(!opened.hides(Paintable::Finish(Finish::Roof), true));
    }
}
