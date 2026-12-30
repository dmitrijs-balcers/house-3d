use crate::ui::{
    icon::Icon,
    widget::{self, shown_if},
};
use bevy::{prelude::*, ui_widgets::Activate, window::RequestRedraw};

const INDENT_PIXELS: f32 = 18.0;

#[derive(Component)]
struct Header;

#[derive(Component)]
struct Arrow;

#[derive(Component)]
struct Rows;

pub fn plugin(app: &mut App) {
    app.add_observer(toggle);
}

pub(crate) fn spawn_collapsible(
    card: &mut ChildSpawnerCommands,
    name: &str,
    total: &str,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|group| {
        group.spawn((
            Header,
            widget::group_row(),
            children![
                (Arrow, widget::icon(Icon::ChevronRight)),
                (
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                    children![widget::label(name)],
                ),
                widget::label(total),
            ],
        ));
        group
            .spawn((
                Rows,
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::left(px(INDENT_PIXELS)).with_bottom(px(6)),
                    ..default()
                },
            ))
            .with_children(fill);
    });
}

fn toggle(
    activated: On<Activate>,
    headers: Query<(&ChildOf, &Children), With<Header>>,
    groups: Query<&Children>,
    mut rows: Query<&mut Node, With<Rows>>,
    mut arrows: Query<&mut ImageNode, With<Arrow>>,
    mut redraw: MessageWriter<RequestRedraw>,
) -> Result {
    let Ok((group, parts)) = headers.get(activated.entity) else {
        return Ok(());
    };
    let mut is_open = false;
    for &part in groups.get(group.parent())? {
        if let Ok(mut node) = rows.get_mut(part) {
            is_open = node.display == Display::None;
            node.display = shown_if(is_open);
        }
    }
    let icon = if is_open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    for &part in parts {
        if let Ok(mut arrow) = arrows.get_mut(part) {
            arrow.image = icon.handle();
        }
    }
    redraw.write(RequestRedraw);
    Ok(())
}
