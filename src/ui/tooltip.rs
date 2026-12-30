use crate::ui::widget::{self, shown_if};
use bevy::{picking::hover::Hovered, prelude::*, ui::UiSystems};

#[derive(Component)]
struct Tooltip;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_hovered.before(UiSystems::Prepare));
}

pub(crate) fn spawn_tooltip_above(
    control: &mut ChildSpawnerCommands,
    name: &str,
    key: Option<&str>,
) {
    control
        .spawn((
            Tooltip,
            Pickable::IGNORE,
            widget::tooltip_surface(Node {
                display: Display::None,
                bottom: percent(100),
                left: percent(50),
                margin: UiRect::bottom(px(8)),
                ..default()
            }),
            UiTransform::from_xy(percent(-50), px(0)),
        ))
        .with_children(|tooltip| {
            tooltip.spawn((Pickable::IGNORE, widget::label(name)));
            if let Some(key) = key {
                tooltip.spawn((Pickable::IGNORE, widget::key_cap(key)));
            }
        });
}

fn show_hovered(
    mut tooltips: Query<(&ChildOf, &mut Node), With<Tooltip>>,
    controls: Query<&Hovered>,
) {
    for (control, mut node) in &mut tooltips {
        let display = shown_if(controls.get(control.parent()).is_ok_and(Hovered::get));
        if node.display != display {
            node.display = display;
        }
    }
}
