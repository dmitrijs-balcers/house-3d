use crate::{
    inspect::selection::ClickMode,
    land::{
        LandRoot,
        site::{HousePlace, TOOLS},
    },
    ui::{
        tooltip,
        widget::{self, shown_if},
    },
    view::camera::View,
};
use bevy::{prelude::*, ui::UiSystems, ui_widgets::Activate, window::RequestRedraw};

#[derive(Component)]
struct Toolbar;

#[derive(Component)]
struct ToolButton(ClickMode);

pub fn plugin(app: &mut App) {
    app.add_observer(spawn)
        .add_observer(remove)
        .add_observer(choose.run_if(resource_exists::<HousePlace>))
        .add_systems(
            PostUpdate,
            (
                show_in_orbit
                    .run_if(resource_changed::<View>.or_eager(any_match_filter::<Added<Toolbar>>)),
                check_current.run_if(
                    resource_changed::<ClickMode>.or_eager(any_match_filter::<Added<Toolbar>>),
                ),
            )
                .before(widget::Style)
                .before(UiSystems::Prepare),
        );
}

fn spawn(_: On<Add<LandRoot>>, mut commands: Commands) {
    let place = Node {
        left: percent(50),
        bottom: px(widget::SCREEN_EDGE_PIXELS),
        ..default()
    };
    widget::spawn_bar(&mut commands, (Toolbar, widget::centered()), place, |bar| {
        for tool in TOOLS {
            bar.spawn((ToolButton(tool.mode), widget::bar_button()))
                .with_children(|button| {
                    button.spawn(widget::icon(tool.icon));
                    button.spawn(widget::label(tool.name));
                    tooltip::spawn_tooltip_above(button, tool.name, Some(tool.key_name));
                });
        }
    });
}

fn remove(_: On<Remove<LandRoot>>, bars: Query<Entity, With<Toolbar>>, mut commands: Commands) {
    for bar in &bars {
        commands.entity(bar).despawn();
    }
}

fn choose(activated: On<Activate>, buttons: Query<&ToolButton>, mut mode: ResMut<ClickMode>) {
    if let Ok(button) = buttons.get(activated.entity) {
        mode.set_if_neq(button.0);
    }
}

fn show_in_orbit(
    view: Res<View>,
    mut bars: Query<&mut Node, With<Toolbar>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    for mut bar in &mut bars {
        bar.display = shown_if(*view == View::Orbit);
        redraw.write(RequestRedraw);
    }
}

fn check_current(
    mode: Res<ClickMode>,
    buttons: Query<(Entity, &ToolButton)>,
    mut commands: Commands,
) {
    for (entity, button) in &buttons {
        widget::check(&mut commands, entity, button.0 == *mode);
    }
}
