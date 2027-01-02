use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
    },
    inspect::selection::{self, Deselect, Selection},
    view::camera::{CameraSystems, View},
};
use bevy::prelude::*;
use std::collections::HashSet;

impl Installation {
    fn key(self) -> Option<KeyCode> {
        match self {
            Self::Electrics => Some(KeyCode::KeyE),
            Self::Plumbing => Some(KeyCode::KeyU),
            Self::HeatPump | Self::Ventilation => None,
        }
    }

    fn can_be_drawn_in(self, view: View) -> bool {
        match self {
            Self::Electrics | Self::Plumbing => true,
            Self::HeatPump | Self::Ventilation => view == View::Orbit,
        }
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct Overlays(pub(crate) HashSet<Installation>);

#[derive(Event)]
pub(crate) struct SwitchOverlay(pub(crate) Installation);

impl Overlays {
    pub(crate) fn are_on(&self, installation: Installation) -> bool {
        self.0.contains(&installation)
    }

    pub(crate) fn is_any_on(&self) -> bool {
        !self.0.is_empty()
    }

    // why: an installation without a drawing for the plan stays on there, and shows again in 3D
    pub(crate) fn draw(&self, installation: Installation, view: View) -> bool {
        self.are_on(installation) && installation.can_be_drawn_in(view)
    }

    fn switched(&self, installation: Installation, selection: Selection) -> (Self, Selection) {
        let page = Selection::of(installation);
        let mut overlays = self.clone();
        if overlays.0.remove(&installation) {
            let is_open = selection == page;
            (overlays, if is_open { Selection(None) } else { selection })
        } else {
            overlays.0.insert(installation);
            (overlays, page)
        }
    }

    fn with_selected(&self, selection: Selection) -> Self {
        let mut overlays = self.clone();
        if let Some(Paintable::Installation(installation)) = selection.0 {
            overlays.0.insert(installation);
        }
        overlays
    }

    fn kept_by(&self, house: &House) -> Self {
        let present = self.0.iter().copied();
        Self(
            present
                .filter(|installation| installation.is_in(house))
                .collect(),
        )
    }
}

pub(crate) fn is_offered(installation: Installation, view: View, house: Option<&House>) -> bool {
    installation.can_be_drawn_in(view) && house.is_some_and(|house| installation.is_in(house))
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Overlays>()
        .add_observer(switch)
        .add_systems(
            Update,
            // why: an opened page ends the tool of the land, which looks for it after the camera
            switch_with_key.before(CameraSystems::Control),
        )
        .add_systems(
            PostUpdate,
            (
                turn_on_selected.run_if(resource_changed::<Selection>),
                turn_off_missing.run_if(resource_exists_and_changed::<House>),
            )
                .chain()
                .in_set(Deselect)
                .after(selection::deselect_missing),
        );
}

fn switch_with_key(keys: Res<ButtonInput<KeyCode>>, mut commands: Commands) {
    for installation in Installation::ALL {
        if (installation.key()).is_some_and(|key| keys.just_pressed(key)) {
            commands.trigger(SwitchOverlay(installation));
        }
    }
}

fn switch(
    asked: On<SwitchOverlay>,
    view: Res<View>,
    house: Option<Res<House>>,
    mut overlays: ResMut<Overlays>,
    mut selection: ResMut<Selection>,
) {
    let installation = asked.0;
    if !is_offered(installation, *view, house.as_deref()) {
        return;
    }
    let (next, selected) = overlays.switched(installation, *selection);
    overlays.set_if_neq(next);
    selection.set_if_neq(selected);
}

fn turn_on_selected(selection: Res<Selection>, mut overlays: ResMut<Overlays>) {
    let next = overlays.with_selected(*selection);
    overlays.set_if_neq(next);
}

fn turn_off_missing(house: Res<House>, mut overlays: ResMut<Overlays>) {
    let next = overlays.kept_by(&house);
    overlays.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;
    use Installation::{Electrics, HeatPump, Plumbing, Ventilation};

    const WALL: Option<Paintable> = Some(Paintable::Wall(0));
    const FIXTURE: Option<Paintable> = Some(Paintable::Fixture(0));

    fn page(installation: Installation) -> Option<Paintable> {
        Selection::of(installation).0
    }

    fn on(installations: &[Installation]) -> Overlays {
        Overlays(installations.iter().copied().collect())
    }

    fn without_water() -> House {
        let mut house = house::askersund();
        house.plumbing = None;
        house
    }

    enum Action {
        Switch(Installation),
        Select(Option<Paintable>),
        ChangeView,
        Load(fn() -> House),
    }

    fn after(
        action: &Action,
        overlays: &Overlays,
        selected: Option<Paintable>,
    ) -> (Overlays, Selection) {
        let selection = Selection(selected);
        match action {
            Action::Switch(installation) => overlays.switched(*installation, selection),
            Action::Select(part) => (overlays.with_selected(Selection(*part)), Selection(*part)),
            Action::ChangeView => (overlays.clone(), selection.after_change_of_view()),
            Action::Load(load) => (overlays.kept_by(&load()), selection.kept_by(&load())),
        }
    }

    #[test]
    fn overlays_and_the_selection_follow_the_rules() {
        use Action::{ChangeView, Load, Select, Switch};
        let both = &[Electrics, Plumbing][..];
        for (rule, drawn, selected, action, expected, next) in [
            (
                1,
                &[][..],
                None,
                Switch(HeatPump),
                &[HeatPump][..],
                page(HeatPump),
            ),
            (1, &[], WALL, Switch(Plumbing), &[Plumbing], page(Plumbing)),
            (
                1,
                &[Electrics],
                page(Electrics),
                Switch(Plumbing),
                both,
                page(Plumbing),
            ),
            (1, both, None, Switch(Plumbing), &[Electrics], None),
            (
                2,
                &[],
                None,
                Select(page(Ventilation)),
                &[Ventilation],
                page(Ventilation),
            ),
            (
                2,
                &[Electrics],
                None,
                Select(page(Plumbing)),
                both,
                page(Plumbing),
            ),
            (2, both, None, Select(page(Plumbing)), both, page(Plumbing)),
            (2, both, page(Plumbing), Select(None), both, None),
            (2, both, page(Plumbing), Select(WALL), both, WALL),
            (2, &[], None, Select(FIXTURE), &[], FIXTURE),
            (
                3,
                both,
                page(Plumbing),
                Switch(Plumbing),
                &[Electrics],
                None,
            ),
            (
                3,
                both,
                page(Electrics),
                Switch(Plumbing),
                &[Electrics],
                page(Electrics),
            ),
            (3, both, WALL, Switch(Plumbing), &[Electrics], WALL),
            (4, both, WALL, ChangeView, both, None),
            (4, both, FIXTURE, ChangeView, both, None),
            (4, both, page(Plumbing), ChangeView, both, page(Plumbing)),
            (
                5,
                both,
                page(Plumbing),
                Load(house::maja_80),
                both,
                page(Plumbing),
            ),
            (
                5,
                both,
                page(Plumbing),
                Load(without_water),
                &[Electrics],
                None,
            ),
            (
                5,
                both,
                page(Electrics),
                Load(without_water),
                &[Electrics],
                page(Electrics),
            ),
            (
                5,
                both,
                Some(Paintable::Wall(usize::MAX)),
                Load(house::askersund),
                both,
                None,
            ),
        ] {
            let found = after(&action, &on(drawn), selected);
            let expected = (on(expected), Selection(next));
            assert_eq!(found, expected, "rule {rule}: {drawn:?} {selected:?}");
        }
    }

    #[test]
    fn only_electrics_and_water_are_drawn_in_the_plan_but_all_stay_on() {
        let all = on(&Installation::ALL);
        for installation in Installation::ALL {
            assert!(all.are_on(installation));
            assert!(all.draw(installation, View::Orbit));
            assert_eq!(
                all.draw(installation, View::Plan),
                [Electrics, Plumbing].contains(&installation)
            );
            assert!(!Overlays::default().draw(installation, View::Orbit));
        }
    }

    #[test]
    fn keys_switch_what_the_house_and_the_view_offer_within_one_frame() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Selection>()
            .init_resource::<View>()
            .insert_resource(house::askersund())
            .add_systems(PostUpdate, selection::deselect_missing.in_set(Deselect))
            .add_plugins(plugin);
        app.update();
        let reload = |world: &mut World| world.insert_resource(house::maja_80());
        let lose_water = |world: &mut World| world.insert_resource(without_water());
        for (key, change, expected, selected) in [
            (
                KeyCode::KeyU,
                (|_| {}) as fn(&mut World),
                &[Plumbing][..],
                page(Plumbing),
            ),
            (
                KeyCode::KeyE,
                |_| {},
                &[Plumbing, Electrics],
                page(Electrics),
            ),
            (
                KeyCode::KeyH,
                reload,
                &[Plumbing, Electrics],
                page(Electrics),
            ),
            (KeyCode::KeyU, |_| {}, &[Electrics], page(Electrics)),
            (
                KeyCode::KeyU,
                |world| world.insert_resource(View::Plan),
                &[Electrics, Plumbing],
                page(Plumbing),
            ),
            (KeyCode::KeyE, |_| {}, &[Plumbing], page(Plumbing)),
            (KeyCode::KeyU, |_| {}, &[], None),
            (
                KeyCode::KeyU,
                |world| world.insert_resource(View::Orbit),
                &[Plumbing],
                page(Plumbing),
            ),
            (KeyCode::KeyH, lose_water, &[], None),
            (KeyCode::KeyU, |_| {}, &[], None),
            (
                KeyCode::KeyH,
                |world| world.insert_resource(Selection::of(HeatPump)),
                &[HeatPump],
                page(HeatPump),
            ),
        ] {
            let world = app.world_mut();
            change(world);
            let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(key);
            app.update();
            let world = app.world();
            assert_eq!(*world.resource::<Overlays>(), on(expected), "{key:?}");
            assert_eq!(world.resource::<Selection>().0, selected, "{key:?}");
        }
    }
}
