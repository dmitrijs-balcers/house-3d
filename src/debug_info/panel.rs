use crate::{
    debug_info::{
        DebugInfo,
        scene::{Cascade, SceneFacts},
        timing::{FrameTime, FrameTimes},
    },
    ui::widget::{self, label, muted_text},
};
use bevy::{prelude::*, time::common_conditions::on_real_timer, ui::UiSystems};
use std::time::Duration;

const WIDTH_PIXELS: f32 = 320.0;
const BELOW_TOP_BAR_PIXELS: f32 = 64.0;
// why: numbers that change in every frame cannot be read
const TIMES_SHOWN_FOR: Duration = Duration::from_millis(250);
const BYTES_PER_MEGABYTE: f64 = 1e6;

type Row = (&'static str, String);

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct TimeValue(usize);

#[derive(Component)]
struct FactValue(usize);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(
        PostUpdate,
        (
            show.run_if(resource_changed::<DebugInfo>),
            write_facts.run_if(resource_changed::<SceneFacts>),
            write_times
                .run_if(resource_equals(DebugInfo::Shown))
                .run_if(on_real_timer(TIMES_SHOWN_FOR)),
        )
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

fn time_rows(times: &FrameTimes) -> [Row; 4] {
    let time = |part: fn(FrameTime) -> Duration| {
        let [last, longest] =
            [part(times.last()), times.longest(part)].map(|time| time.as_secs_f32() * 1000.0);
        format!("{last:.1} ms, up to {longest:.1}")
    };
    [
        (
            "Frames in the last second",
            times.in_last_second().to_string(),
        ),
        ("App work", time(|frame| frame.app)),
        ("Drawing work", time(|frame| frame.drawing)),
        ("Wait for screen and GPU", time(|frame| frame.waiting)),
    ]
}

fn fact_rows(facts: &SceneFacts) -> [Row; 8] {
    let edges = match facts.samples {
        1 => "SMAA".to_owned(),
        samples => format!("MSAA {samples}×"),
    };
    let corners = if facts.has_shaded_corners {
        "On"
    } else {
        "Off"
    };
    let memory = facts.mesh_bytes.map_or_else(
        || "Unknown".to_owned(),
        |bytes| format!("{:.0} MB", bytes / BYTES_PER_MEGABYTE),
    );
    [
        ("Camera to house", format!("{:.1} m", facts.camera_meters)),
        ("Meshes in view", facts.meshes_in_view.to_string()),
        (
            "Meshes in shadow maps",
            per_cascade(facts, |cascade| cascade.meshes.to_string()),
        ),
        (
            "Shadow maps end at",
            per_cascade(facts, |cascade| format!("{:.0} m", cascade.end_meters)),
        ),
        ("Shadow map size", format!("{} px", facts.shadow_map_pixels)),
        ("Lamps with shadows", facts.lamps.to_string()),
        (
            "Smooth edges, shaded corners",
            format!("{edges}, {corners}"),
        ),
        ("Memory for meshes", memory),
    ]
}

fn per_cascade(facts: &SceneFacts, text: impl Fn(&Cascade) -> String) -> String {
    if facts.cascades.is_empty() {
        return "No shadows".to_owned();
    }
    let texts: Vec<_> = facts.cascades.iter().map(text).collect();
    texts.join(" · ")
}

fn spawn(times: Res<FrameTimes>, facts: Res<SceneFacts>, mut commands: Commands) {
    let place = Node {
        top: px(BELOW_TOP_BAR_PIXELS),
        display: Display::None,
        ..widget::top_left()
    };
    widget::spawn_card(&mut commands, Panel, place, WIDTH_PIXELS, |card| {
        for (number, (name, value)) in time_rows(&times).into_iter().enumerate() {
            card.spawn(row(name, (TimeValue(number), label(&value))));
        }
        card.spawn(widget::separator());
        for (number, (name, value)) in fact_rows(&facts).into_iter().enumerate() {
            card.spawn(row(name, (FactValue(number), label(&value))));
        }
    });
}

fn row(name: &str, value: impl Bundle) -> impl Bundle {
    (widget::spread_row(), children![muted_text(name), value])
}

fn show(debug_info: Res<DebugInfo>, mut panel: Single<&mut Node, With<Panel>>) {
    panel.display = widget::shown_if(*debug_info == DebugInfo::Shown);
}

fn write_times(times: Res<FrameTimes>, mut values: Query<(&TimeValue, &mut Text)>) {
    let rows = time_rows(&times);
    for (TimeValue(number), mut text) in &mut values {
        if let Some((_, value)) = rows.get(*number) {
            text.set_if_neq(Text::new(value));
        }
    }
}

fn write_facts(facts: Res<SceneFacts>, mut values: Query<(&FactValue, &mut Text)>) {
    let rows = fact_rows(&facts);
    for (FactValue(number), mut text) in &mut values {
        if let Some((_, value)) = rows.get(*number) {
            text.set_if_neq(Text::new(value));
        }
    }
}
