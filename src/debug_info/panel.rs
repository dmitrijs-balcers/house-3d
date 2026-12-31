use crate::{
    debug_info::{
        DebugInfo,
        frame_chart::{self, HEIGHT_PIXELS, PARTS, Part, frame_chart},
        scene::{Cascade, SceneFacts},
        timing::FrameTimes,
    },
    sky::MOST_SHADOW_CASCADES,
    ui::widget,
};
use bevy::{prelude::*, time::common_conditions::on_real_timer, ui::UiSystems};
use std::time::Duration;

const FONT: &[u8] = include_bytes!("../../assets/fonts/fira_mono/FiraMono-subset.ttf");
const FONT_PIXELS: f32 = 10.0;
const WIDTH_PIXELS: f32 = 280.0;
const PADDING_PIXELS: f32 = 12.0;
const BELOW_TOP_BAR_PIXELS: f32 = 64.0;
const ROW_PIXELS: f32 = 14.0;
const TIME_WIDTH_PIXELS: f32 = 44.0;
const MESH_NAME_WIDTH_PIXELS: f32 = 86.0;
const MESH_COUNT_WIDTH_PIXELS: f32 = 36.0;
const BAR_PIXELS: f32 = 6.0;
const BACKGROUND: Color = Color::srgb(0.047, 0.055, 0.063);
const LINE: Color = Color::srgb(0.16, 0.18, 0.2);
const INK: Color = Color::srgb(0.9, 0.92, 0.94);
const MUTED_INK: Color = Color::srgb(0.56, 0.6, 0.65);
// why: numbers that change in every frame cannot be read
const TIMES_SHOWN_FOR: Duration = Duration::from_millis(250);
const BYTES_PER_MEGABYTE: f64 = 1e6;

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct TimeReadout(Box<dyn Fn(&FrameTimes) -> String + Send + Sync>);

#[derive(Component)]
struct FactReadout(Box<dyn Fn(&SceneFacts) -> String + Send + Sync>);

#[derive(Clone, Copy)]
enum MeshGroup {
    View,
    Cascade(usize),
}

impl MeshGroup {
    fn name(self, facts: &SceneFacts) -> String {
        match self {
            Self::View => "in view".to_owned(),
            Self::Cascade(number) => facts
                .cascades
                .get(number)
                .map(|cascade| format!("shadow {:.0} m", cascade.end_meters))
                .unwrap_or_default(),
        }
    }

    fn meshes(self, facts: &SceneFacts) -> Option<usize> {
        match self {
            Self::View => Some(facts.meshes_in_view),
            Self::Cascade(number) => facts.cascades.get(number).map(|cascade| cascade.meshes),
        }
    }
}

#[derive(Component)]
struct MeshRow(MeshGroup);

#[derive(Component)]
struct MeshBar(MeshGroup);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(
        PostUpdate,
        (
            show.run_if(resource_changed::<DebugInfo>),
            (write_facts, size_mesh_bars).run_if(resource_changed::<SceneFacts>),
            (write_times, frame_chart::draw)
                .run_if(resource_equals(DebugInfo::Shown).and_then(on_real_timer(TIMES_SHOWN_FOR))),
        )
            .before(UiSystems::Prepare),
    );
}

struct Typeface(Handle<Font>);

impl Typeface {
    fn text(&self, content: &str, color: Color) -> impl Bundle + use<> {
        (
            Text::new(content),
            TextFont {
                font: self.0.clone().into(),
                font_size: FONT_PIXELS.into(),
                ..default()
            },
            TextLayout::no_wrap(),
            TextColor(color),
        )
    }

    fn time<T: Fn(&FrameTimes) -> String + Send + Sync + 'static>(
        &self,
        color: Color,
        text: T,
    ) -> impl Bundle + use<T> {
        (self.text("", color), TimeReadout(Box::new(text)))
    }

    fn fact<T: Fn(&SceneFacts) -> String + Send + Sync + 'static>(
        &self,
        color: Color,
        text: T,
    ) -> impl Bundle + use<T> {
        (self.text("", color), FactReadout(Box::new(text)))
    }
}

fn spawn(
    mut fonts: ResMut<Assets<Font>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let typeface = Typeface(fonts.add(Font::from_bytes(FONT.to_vec())));
    let node = Node {
        position_type: PositionType::Absolute,
        top: px(BELOW_TOP_BAR_PIXELS),
        display: Display::None,
        flex_direction: FlexDirection::Column,
        width: px(WIDTH_PIXELS),
        padding: UiRect::all(px(PADDING_PIXELS)),
        border: UiRect::all(px(1)),
        ..widget::top_left()
    };
    commands
        .spawn((
            Panel,
            node,
            BackgroundColor(BACKGROUND),
            BorderColor::all(LINE),
        ))
        .with_children(|panel| {
            spawn_times(panel, &typeface, &mut images);
            panel.spawn(line());
            spawn_meshes(panel, &typeface);
            panel.spawn(line());
            spawn_facts(panel, &typeface);
        });
}

fn spawn_times(panel: &mut ChildSpawnerCommands, typeface: &Typeface, images: &mut Assets<Image>) {
    panel.spawn((
        spread_row(),
        children![
            typeface.text("frame time, ms", MUTED_INK),
            typeface.time(INK, |times| format!("{} frames/s", times.in_last_second())),
        ],
    ));
    let scale = Node {
        height: px(HEIGHT_PIXELS),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::End,
        ..default()
    };
    panel.spawn((
        Node {
            margin: UiRect::vertical(px(6)),
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![
            frame_chart(images),
            (
                scale,
                children![
                    typeface.text("33", MUTED_INK),
                    typeface.text("17", MUTED_INK),
                    typeface.text("0", MUTED_INK),
                ],
            ),
        ],
    ));
    panel.spawn((
        row(),
        children![
            (column_that_grows(), children![]),
            (
                right_column(TIME_WIDTH_PIXELS),
                children![typeface.text("last", MUTED_INK)],
            ),
            (
                right_column(TIME_WIDTH_PIXELS),
                children![typeface.text("max", MUTED_INK)],
            ),
        ],
    ));
    for part in PARTS {
        panel.spawn(part_row(typeface, &part));
    }
}

fn part_row(typeface: &Typeface, part: &Part) -> impl Bundle + use<> {
    let time = part.time;
    (
        row(),
        children![
            (
                Node {
                    width: px(BAR_PIXELS),
                    height: px(BAR_PIXELS),
                    margin: UiRect::right(px(6)),
                    ..default()
                },
                BackgroundColor(part.color),
            ),
            (
                column_that_grows(),
                children![typeface.text(part.name, MUTED_INK)],
            ),
            (
                right_column(TIME_WIDTH_PIXELS),
                children![typeface.time(INK, move |times| milliseconds(time(times.last())))],
            ),
            (
                right_column(TIME_WIDTH_PIXELS),
                children![typeface.time(INK, move |times| milliseconds(times.longest(time)))],
            ),
        ],
    )
}

fn milliseconds(time: Duration) -> String {
    format!("{:.1}", time.as_secs_f32() * 1000.0)
}

fn spawn_meshes(panel: &mut ChildSpawnerCommands, typeface: &Typeface) {
    panel.spawn((row(), children![typeface.text("meshes", MUTED_INK)]));
    let cascades = (0..MOST_SHADOW_CASCADES).map(MeshGroup::Cascade);
    for group in std::iter::once(MeshGroup::View).chain(cascades) {
        panel.spawn((
            MeshRow(group),
            row(),
            children![
                (
                    Node {
                        width: px(MESH_NAME_WIDTH_PIXELS),
                        ..default()
                    },
                    children![typeface.fact(MUTED_INK, move |facts| group.name(facts))],
                ),
                (
                    column_that_grows(),
                    children![(
                        MeshBar(group),
                        Node {
                            height: px(BAR_PIXELS),
                            min_width: px(1),
                            ..default()
                        },
                        BackgroundColor(MUTED_INK),
                    )],
                ),
                (
                    right_column(MESH_COUNT_WIDTH_PIXELS),
                    children![typeface.fact(INK, move |facts| {
                        group
                            .meshes(facts)
                            .map(|meshes| meshes.to_string())
                            .unwrap_or_default()
                    })],
                ),
            ],
        ));
    }
}

fn spawn_facts(panel: &mut ChildSpawnerCommands, typeface: &Typeface) {
    let facts: [(&str, fn(&SceneFacts) -> String); 6] = [
        ("camera", |facts| format!("{:.1} m", facts.camera_meters)),
        ("shadow map", shadow_map),
        ("edges", edges),
        ("corners", corners),
        ("lamps", |facts| facts.lamps.to_string()),
        ("mesh data", mesh_data),
    ];
    panel
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
            column_gap: px(16),
            ..default()
        })
        .with_children(|grid| {
            for (name, text) in facts {
                grid.spawn((
                    spread_row(),
                    children![typeface.text(name, MUTED_INK), typeface.fact(INK, text)],
                ));
            }
        });
}

fn shadow_map(facts: &SceneFacts) -> String {
    if facts.cascades.is_empty() {
        "off".to_owned()
    } else {
        format!("{} px", facts.shadow_map_pixels)
    }
}

fn edges(facts: &SceneFacts) -> String {
    match facts.samples {
        1 => "SMAA".to_owned(),
        samples => format!("MSAA {samples}x"),
    }
}

fn corners(facts: &SceneFacts) -> String {
    let text = if facts.has_shaded_corners {
        "shaded"
    } else {
        "plain"
    };
    text.to_owned()
}

fn mesh_data(facts: &SceneFacts) -> String {
    facts.mesh_bytes.map_or_else(
        || "unknown".to_owned(),
        |bytes| format!("{:.0} MB", bytes / BYTES_PER_MEGABYTE),
    )
}

fn row() -> Node {
    Node {
        height: px(ROW_PIXELS),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spread_row() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..row()
    }
}

fn column_that_grows() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        ..default()
    }
}

fn right_column(width_pixels: f32) -> Node {
    Node {
        width: px(width_pixels),
        justify_content: JustifyContent::End,
        ..default()
    }
}

fn line() -> impl Bundle {
    (
        Node {
            height: px(1),
            margin: UiRect::vertical(px(8)),
            ..default()
        },
        BackgroundColor(LINE),
    )
}

fn show(debug_info: Res<DebugInfo>, mut panel: Single<&mut Node, With<Panel>>) {
    panel.display = widget::shown_if(*debug_info == DebugInfo::Shown);
}

fn write_times(times: Res<FrameTimes>, mut readouts: Query<(&TimeReadout, &mut Text)>) {
    for (TimeReadout(content), mut text) in &mut readouts {
        text.set_if_neq(Text::new(content(&times)));
    }
}

fn write_facts(facts: Res<SceneFacts>, mut readouts: Query<(&FactReadout, &mut Text)>) {
    for (FactReadout(content), mut text) in &mut readouts {
        text.set_if_neq(Text::new(content(&facts)));
    }
}

fn size_mesh_bars(
    facts: Res<SceneFacts>,
    mut rows: Query<(&MeshRow, &mut Node), Without<MeshBar>>,
    mut bars: Query<(&MeshBar, &mut Node)>,
) -> Result {
    for (MeshRow(group), mut row) in &mut rows {
        row.display = widget::shown_if(group.meshes(&facts).is_some());
    }
    let in_shadows = facts.cascades.iter().map(|Cascade { meshes, .. }| *meshes);
    let most = in_shadows.fold(facts.meshes_in_view, usize::max).max(1);
    for (MeshBar(group), mut bar) in &mut bars {
        if let Some(meshes) = group.meshes(&facts) {
            bar.width = percent(u8::try_from(meshes * 100 / most)?);
        }
    }
    Ok(())
}
