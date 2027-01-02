use crate::{
    house::House,
    inspect::selection::{Deselect, Selection},
    installations::{fixture_runs, overlays::Overlays},
};
use bevy::prelude::*;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum Emphasis {
    #[default]
    House,
    Services,
}

impl Emphasis {
    fn of(overlays: &Overlays, selection: Selection, house: &House) -> Self {
        let shows_runs = || !fixture_runs::of_selected(selection, house).is_empty();
        if overlays.is_any_on() || shows_runs() {
            Self::Services
        } else {
            Self::House
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Emphasis>().add_systems(
        PostUpdate,
        choose
            .run_if(
                resource_exists::<House>.and_then(
                    resource_changed::<Overlays>
                        .or_eager(resource_changed::<Selection>)
                        .or_eager(resource_changed::<House>),
                ),
            )
            .after(Deselect),
    );
}

pub(crate) fn choose(
    overlays: Res<Overlays>,
    selection: Res<Selection>,
    house: Res<House>,
    mut emphasis: ResMut<Emphasis>,
) {
    emphasis.set_if_neq(Emphasis::of(&overlays, *selection, &house));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        house::{
            self,
            paintable::{Installation, Paintable},
        },
        installations::electrics,
        view::camera::View,
    };

    fn emphasis(overlays: &[Installation], selected: Option<Paintable>, house: &House) -> Emphasis {
        let overlays = Overlays(overlays.iter().copied().collect());
        Emphasis::of(&overlays, Selection(selected), house)
    }

    #[test]
    fn any_overlay_puts_the_services_first_whatever_is_selected() {
        let house = house::askersund();
        for selected in [None, Some(Paintable::Wall(0)), Some(Paintable::Slab(0))] {
            assert_eq!(emphasis(&[], selected, &house), Emphasis::House);
            for installation in Installation::ALL {
                let with_overlay = emphasis(&[installation], selected, &house);
                assert_eq!(with_overlay, Emphasis::Services, "{installation:?}");
            }
            let all = emphasis(&Installation::ALL, selected, &house);
            assert_eq!(all, Emphasis::Services);
        }
    }

    #[test]
    fn a_selected_fixture_puts_the_services_first_only_when_a_cable_or_pipe_leads_to_it() {
        for house in house::all() {
            for number in 0..=house.fixtures.len() {
                let part = Paintable::Fixture(number);
                let has_cable = !electrics::routes_to(part, &house).is_empty();
                let fixture = house.fixtures.get(number);
                let has_pipes = fixture.is_some_and(|fixture| fixture.water_use().is_some());
                let expected = if has_cable || has_pipes {
                    Emphasis::Services
                } else {
                    Emphasis::House
                };
                assert_eq!(emphasis(&[], Some(part), &house), expected, "{part:?}");
            }
        }
    }

    #[test]
    fn a_house_without_the_fixture_ends_the_services_in_the_same_frame() {
        let house = house::askersund();
        let fixture = (0..house.fixtures.len())
            .map(Paintable::Fixture)
            .find(|part| !electrics::routes_to(*part, &house).is_empty());
        let mut app = App::new();
        app.init_resource::<Overlays>()
            .init_resource::<View>()
            .insert_resource(Selection(fixture))
            .insert_resource(house)
            .add_systems(
                PostUpdate,
                crate::inspect::selection::deselect_missing.in_set(Deselect),
            )
            .add_plugins(plugin);
        app.update();
        assert_eq!(*app.world().resource::<Emphasis>(), Emphasis::Services);
        let mut empty = house::askersund();
        empty.fixtures.clear();
        app.insert_resource(empty);
        app.update();
        assert_eq!(*app.world().resource::<Emphasis>(), Emphasis::House);
    }
}
