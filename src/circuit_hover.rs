use crate::{reveal::Reveal, widget};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    picking::hover::Hovered,
    prelude::*,
    ui::UiSystems,
};

#[derive(Component)]
#[require(Hovered, BackgroundColor(Color::NONE))]
pub(crate) struct CircuitRow(pub(crate) u16);

#[derive(Component)]
struct CircuitDrawing {
    number: u16,
    layers: RenderLayers,
}

pub(crate) fn drawing_of(number: u16, layers: RenderLayers) -> impl Bundle {
    let drawing = CircuitDrawing {
        number,
        layers: layers.clone(),
    };
    (drawing, layers)
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (color_rows, show_only_hovered)
            // why: another view draws the cables anew while the same row stays hovered
            .after(Reveal)
            .before(UiSystems::Prepare)
            .before(VisibilitySystems::VisibilityPropagate),
    );
}

fn color_rows(mut rows: Query<(&Hovered, &mut BackgroundColor), With<CircuitRow>>) {
    for (hovered, mut background) in &mut rows {
        let color = if hovered.get() {
            widget::MUTED_COLOR
        } else {
            Color::NONE
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

// why: many cables share a way, so a brighter color would stay hidden among the others
fn show_only_hovered(
    rows: Query<(&CircuitRow, &Hovered)>,
    mut drawings: Query<(&CircuitDrawing, &mut RenderLayers)>,
) {
    let hovered_number = rows
        .iter()
        .find_map(|(row, hovered)| hovered.get().then_some(row.0));
    for (drawing, mut layers) in &mut drawings {
        // why: the lines of the plan are gizmos, which ignore visibility but not layers
        let shown = if hovered_number.is_none_or(|number| number == drawing.number) {
            drawing.layers.clone()
        } else {
            RenderLayers::none()
        };
        layers.set_if_neq(shown);
    }
}
