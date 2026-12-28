use crate::{
    house::{House, HouseFile},
    paintable::Description,
    selection::{Deselect, Selection},
    surface::{Surface, Surfaces},
    widget::{self, ButtonColors, Pictogram},
};
use bevy::{
    camera::visibility::VisibilitySystems, prelude::*, ui::UiSystems, ui_widgets::Activate,
    window::RequestRedraw,
};

const EDGE_PIXELS: f32 = 12.0;
const CARD_WIDTH_PIXELS: f32 = 270.0;

#[derive(Component)]
struct Picker;

#[derive(Component)]
struct Choice(Surface);

#[derive(Resource, Default, Clone, Copy, PartialEq)]
enum Layout {
    #[default]
    List,
    Icons,
}

#[derive(Component)]
struct LayoutTab(Layout);

struct Look {
    color: Color,
    texture: Option<Handle<Image>>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Layout>()
        .add_observer(repaint)
        .add_observer(switch_layout)
        .add_systems(
            PostUpdate,
            show_picker
                .run_if(
                    resource_changed::<Selection>
                        .or_else(resource_changed::<Layout>)
                        .or_else(resource_exists_and_changed::<House>),
                )
                .after(Deselect)
                .before(widget::color_buttons)
                .before(VisibilitySystems::VisibilityPropagate)
                .before(UiSystems::Prepare),
        );
}

fn show_picker(
    selection: Res<Selection>,
    layout: Res<Layout>,
    house: Option<Res<House>>,
    surfaces: Res<Surfaces>,
    materials: Res<Assets<StandardMaterial>>,
    previous: Query<Entity, With<Picker>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: the backgrounds of a new card appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
    for picker in &previous {
        commands.entity(picker).despawn();
    }
    let Some((house, part)) = house.zip(selection.0) else {
        return;
    };
    let Some((description, current)) = part.describe(&house).zip(part.surface(&house)) else {
        return;
    };
    commands
        .spawn((
            Picker,
            Node {
                position_type: PositionType::Absolute,
                top: px(EDGE_PIXELS),
                right: px(EDGE_PIXELS),
                ..default()
            },
        ))
        .with_children(|picker| {
            picker
                .spawn(widget::card(CARD_WIDTH_PIXELS))
                .with_children(|card| {
                    card.spawn(header(&description, *layout));
                    card.spawn(widget::separator());
                    let choices = part.choices(&house).into_iter().map(|surface| {
                        let material = materials.get(&surfaces.material(surface).0);
                        let look = Look {
                            color: material.map_or(Color::NONE, |material| material.base_color),
                            texture: material
                                .and_then(|material| material.base_color_texture.clone()),
                        };
                        (surface, look)
                    });
                    match *layout {
                        Layout::List => {
                            for (surface, look) in choices {
                                card.spawn(named_choice(surface, current, look));
                            }
                        }
                        Layout::Icons => {
                            card.spawn(widget::icon_grid()).with_children(|grid| {
                                for (surface, look) in choices {
                                    grid.spawn(icon_choice(surface, current, look));
                                }
                            });
                            // why: some textures look alike when small
                            card.spawn(widget::muted_text(current.name()));
                        }
                    }
                });
        });
}

fn header(description: &Description, layout: Layout) -> impl Bundle {
    (
        Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Start,
            column_gap: px(8),
            ..default()
        },
        children![
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    // why: a long room name must not push the tabs out of the card
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                children![
                    widget::title(description.name),
                    widget::muted_text(description.extent),
                ],
            ),
            (
                widget::tab_list(),
                children![
                    layout_tab(Layout::List, layout),
                    layout_tab(Layout::Icons, layout),
                ],
            ),
        ],
    )
}

fn layout_tab(layout: Layout, current: Layout) -> impl Bundle {
    let (name, pictogram) = match layout {
        Layout::List => ("Show as list", Pictogram::Lines),
        Layout::Icons => ("Show as icons", Pictogram::Squares),
    };
    let (colors, color) = if layout == current {
        (ButtonColors::CHOSEN_TAB, widget::TEXT_COLOR)
    } else {
        (ButtonColors::TAB, widget::MUTED_TEXT_COLOR)
    };
    (
        LayoutTab(layout),
        widget::pictogram_tab(name, pictogram, colors, color),
    )
}

fn named_choice(surface: Surface, current: Surface, look: Look) -> impl Bundle {
    let colors = if surface == current {
        ButtonColors::CHOSEN_ROW
    } else {
        ButtonColors::ROW
    };
    (
        Choice(surface),
        widget::choice_row(colors),
        children![
            widget::swatch(widget::SMALL_SWATCH_PIXELS, look.color, look.texture),
            widget::label(surface.name())
        ],
    )
}

fn icon_choice(surface: Surface, current: Surface, look: Look) -> impl Bundle {
    let colors = if surface == current {
        ButtonColors::CHOSEN_ICON
    } else {
        ButtonColors::ICON
    };
    (
        Choice(surface),
        AccessibleLabel::new(surface.name()),
        widget::choice_icon(colors),
        children![widget::swatch(
            widget::LARGE_SWATCH_PIXELS,
            look.color,
            look.texture
        )],
    )
}

fn switch_layout(activated: On<Activate>, tabs: Query<&LayoutTab>, mut layout: ResMut<Layout>) {
    if let Ok(tab) = tabs.get(activated.entity) {
        layout.set_if_neq(tab.0);
    }
}

fn repaint(
    activated: On<Activate>,
    choices: Query<&Choice>,
    selection: Res<Selection>,
    file: Res<HouseFile>,
) {
    let Some((choice, part)) = choices.get(activated.entity).ok().zip(selection.0) else {
        return;
    };
    // why: the saved file reloads by itself, so the house always shows what the file says
    if let Err(error) = file.repaint(part, choice.0) {
        error!("Cannot save the new surface: {error}");
    }
}
