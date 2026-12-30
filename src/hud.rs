pub(crate) mod switcher;

use crate::{
    house::{door::Doors, roof::Roofs},
    inspect::{selection::Selection, wall_role::WallTypes},
    installations::electrics,
    ui::widget::{self, muted_text},
    view::camera::{PlanStyle, View},
};
use bevy::{ecs::system::SystemParam, prelude::*, ui::UiSystems, ui_widgets::Activate};

#[derive(Component, Clone, Copy)]
enum Control {
    Show(View),
    Toggle(Setting),
}

#[derive(Clone, Copy)]
enum Setting {
    Roofs,
    Doors,
    WallTypes,
    Electrics,
    Textures,
}

#[derive(SystemParam)]
struct Settings<'w> {
    roofs: ResMut<'w, Roofs>,
    doors: ResMut<'w, Doors>,
    wall_types: ResMut<'w, WallTypes>,
    selection: ResMut<'w, Selection>,
    style: ResMut<'w, PlanStyle>,
}

impl Settings<'_> {
    fn is_on(&self, setting: Setting) -> bool {
        match setting {
            Setting::Roofs => *self.roofs == Roofs::Shown,
            Setting::Doors => *self.doors == Doors::Open,
            Setting::WallTypes => *self.wall_types == WallTypes::Shown,
            Setting::Electrics => electrics::is_shown(&self.selection),
            Setting::Textures => *self.style == PlanStyle::Textured,
        }
    }

    fn toggle(&mut self, setting: Setting) {
        match setting {
            Setting::Roofs => *self.roofs = self.roofs.toggled(),
            Setting::Doors => *self.doors = self.doors.toggled(),
            Setting::WallTypes => self.wall_types.toggle(&mut self.roofs),
            Setting::Electrics => electrics::toggle(&mut self.selection),
            Setting::Textures => *self.style = self.style.toggled(),
        }
    }
}

#[derive(Component)]
pub(crate) struct Hud;

#[derive(Component)]
struct OnlyIn(View);

#[derive(Component)]
struct Hints;

pub fn plugin(app: &mut App) {
    let is_new = any_match_filter::<Added<Hud>>;
    app.add_plugins(switcher::plugin)
        .add_systems(Startup, spawn)
        .add_observer(activate)
        .add_systems(
            // why: after Update, where keys switch the same states as the buttons
            PostUpdate,
            (
                show_controls_of_view.run_if(resource_changed::<View>.or_eager(is_new)),
                show_hints.run_if(resource_changed::<Selection>.or_eager(is_new)),
                check_controls.run_if(
                    resource_changed::<View>
                        .or_eager(resource_changed::<Roofs>)
                        .or_eager(resource_changed::<Doors>)
                        .or_eager(resource_changed::<WallTypes>)
                        .or_eager(resource_changed::<Selection>)
                        .or_eager(resource_changed::<PlanStyle>)
                        .or_eager(is_new),
                ),
            )
                .before(widget::Style)
                .before(UiSystems::Prepare),
        );
}

pub(crate) fn spawn(mut commands: Commands) {
    widget::spawn_card(
        &mut commands,
        Hud,
        widget::top_left(),
        widget::NARROW_CARD_PIXELS,
        |card| {
            switcher::spawn(card);
            card.spawn(widget::separator());
            card.spawn(widget::field("View", "P", view_tabs()));
            card.spawn((OnlyIn(View::Orbit), switch(Setting::Roofs, "Roofs", "H")));
            card.spawn((
                OnlyIn(View::Orbit),
                switch(Setting::Doors, "Open doors", "O"),
            ));
            card.spawn((
                OnlyIn(View::Orbit),
                switch(Setting::WallTypes, "Wall types", "W"),
            ));
            card.spawn(switch(Setting::Electrics, "Electrics", "E"));
            card.spawn((
                OnlyIn(View::Plan),
                switch(Setting::Textures, "Textures", "T"),
            ));
            card.spawn((
                Hints,
                Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|hints| {
                hints.spawn(widget::separator());
                hints.spawn((OnlyIn(View::Orbit), gesture("Orbit", "Right-drag")));
                hints.spawn((OnlyIn(View::Orbit), gesture("Pan", "Shift + right-drag")));
                hints.spawn((OnlyIn(View::Plan), gesture("Pan", "Right-drag")));
                hints.spawn(gesture("Zoom", "Scroll"));
            });
        },
    );
}

fn view_tabs() -> impl Bundle {
    (
        widget::tab_list(),
        children![
            (Control::Show(View::Orbit), widget::tab("3D")),
            (Control::Show(View::Plan), widget::tab("Plan")),
        ],
    )
}

fn switch(setting: Setting, name: &str, key: &str) -> impl Bundle {
    (Control::Toggle(setting), widget::switch(name, key))
}

fn gesture(action: &str, input: &str) -> impl Bundle {
    (
        widget::spread_row(),
        children![muted_text(action), widget::key_cap(input)],
    )
}

fn activate(
    activated: On<Activate>,
    controls: Query<&Control>,
    mut view: ResMut<View>,
    mut settings: Settings,
) {
    match controls.get(activated.entity) {
        Ok(Control::Show(shown)) => *view = *shown,
        Ok(Control::Toggle(setting)) => settings.toggle(*setting),
        Err(_) => {}
    }
}

fn check_controls(
    view: Res<View>,
    settings: Settings,
    controls: Query<(Entity, &Control)>,
    mut commands: Commands,
) {
    for (entity, control) in &controls {
        let is_checked = match control {
            Control::Show(shown) => *shown == *view,
            Control::Toggle(setting) => settings.is_on(*setting),
        };
        widget::check(&mut commands, entity, is_checked);
    }
}

// why: the cards of a selected part need the height
fn show_hints(selection: Res<Selection>, mut hints: Single<&mut Node, With<Hints>>) {
    hints.display = widget::shown_if(selection.0.is_none());
}

fn show_controls_of_view(view: Res<View>, mut parts: Query<(&OnlyIn, &mut Node)>) {
    for (only_in, mut node) in &mut parts {
        node.display = widget::shown_if(only_in.0 == *view);
    }
}
