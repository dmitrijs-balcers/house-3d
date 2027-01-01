use crate::{
    history::History,
    house::{House, HouseFile},
    inspect::{section_title, selection::Selection},
    panel::{Page, PanelBody, PanelSystems},
    surfaces::surface::{Surface, Surfaces},
    ui::widget,
};
use bevy::{prelude::*, ui::Checked, ui_widgets::Activate, window::RequestRedraw};

const TEXTURE_ZOOM: f32 = 3.0;
const CHIP_GAP_PIXELS: f32 = 6.0;

#[derive(Component)]
struct Choice(Surface);

pub fn plugin(app: &mut App) {
    app.add_observer(repaint).add_systems(
        PostUpdate,
        show_choices
            .in_set(PanelSystems::Choices)
            .run_if(resource_exists::<House>),
    );
}

fn show_choices(
    page: Res<Page>,
    house: Res<House>,
    surfaces: Res<Surfaces>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    mut body: PanelBody,
) {
    let Page::Part(part) = *page else {
        return;
    };
    let Some(current) = part.surface(&house) else {
        return;
    };
    body.fill(|panel| {
        panel.spawn(section_title("Finish"));
        panel.spawn(chip_rows()).with_children(|chips| {
            for surface in part.choices(&house) {
                let look = materials
                    .get(&surfaces.material(surface).0)
                    .map_or_else(Look::default, |material| {
                        look_of(surface, material, &images)
                    });
                chips
                    .spawn(choice(surface, look))
                    .insert_if(Checked, || surface == current);
            }
        });
    });
}

fn chip_rows() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: px(CHIP_GAP_PIXELS),
        row_gap: px(CHIP_GAP_PIXELS),
        flex_shrink: 0.0,
        ..default()
    }
}

fn choice(surface: Surface, look: Look) -> impl Bundle {
    (
        Choice(surface),
        widget::chip(),
        children![
            (
                widget::swatch(widget::SWATCH_PIXELS, look.image),
                look.stripes
            ),
            widget::label(surface.name())
        ],
    )
}

#[derive(Default)]
struct Look {
    image: ImageNode,
    stripes: BackgroundGradient,
}

fn look_of(surface: Surface, material: &StandardMaterial, images: &Assets<Image>) -> Look {
    if surface == Surface::StandingSeam {
        return Look {
            image: ImageNode::solid_color(Color::NONE),
            stripes: seam_stripes(material.base_color),
        };
    }
    let image = match &material.base_color_texture {
        None => ImageNode::solid_color(material.base_color),
        Some(texture) => {
            let image = ImageNode::new(texture.clone()).with_color(material.base_color);
            match images.get(texture) {
                Some(size) => image.with_rect(middle_square(size.size_f32())),
                None => image,
            }
        }
    };
    Look { image, ..default() }
}

// why: seams are shapes on the house, so there is no texture to show
fn seam_stripes(sheet: Color) -> BackgroundGradient {
    let bands = [
        (sheet, 0.0, 22.0),
        (sheet.lighter(0.25), 22.0, 28.0),
        (sheet.darker(0.15), 28.0, 34.0),
        (sheet, 34.0, 72.0),
        (sheet.lighter(0.25), 72.0, 78.0),
        (sheet.darker(0.15), 78.0, 84.0),
        (sheet, 84.0, 100.0),
    ];
    let stops = bands
        .into_iter()
        .flat_map(|(color, from, to)| [from, to].map(|at| ColorStop::percent(color, at)))
        .collect();
    BackgroundGradient::from(LinearGradient::to_right(stops))
}

// why: a whole texture in a small square is too fine to show boards, tiles or grain
fn middle_square(texture: Vec2) -> Rect {
    Rect::from_center_size(
        texture / 2.0,
        Vec2::splat(texture.min_element() / TEXTURE_ZOOM),
    )
}

fn repaint(
    activated: On<Activate>,
    choices: Query<&Choice>,
    selection: Res<Selection>,
    house: Option<Res<House>>,
    mut file: ResMut<HouseFile>,
    mut history: ResMut<History>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Some((choice, part)) = choices.get(activated.entity).ok().zip(selection.0) else {
        return;
    };
    let Some(before) = house.and_then(|house| part.surface(&house)) else {
        return;
    };
    let after = choice.0;
    match file.repaint(part, after) {
        Ok(()) => {
            history.note_finish(part, before, after);
            // why: the house is read again, so that it always shows what the file says
            file.set_changed();
            redraw.write(RequestRedraw);
        }
        Err(error) => error!("Cannot save the new surface: {error}"),
    }
}
