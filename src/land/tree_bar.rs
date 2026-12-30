use crate::{
    land::{LandSystems, tree::Clearing},
    panel::PanelSystems,
    ui::widget::{self, shown_if},
};
use bevy::{prelude::*, ui::UiSystems};

const HEIGHT_PIXELS: f32 = 8.0;
const RADIUS_PIXELS: f32 = 2.0;
const REMOVE_COLOR: Color = Color::srgb(0.863, 0.149, 0.149);
const AT_RISK_COLOR: Color = Color::srgb(0.961, 0.62, 0.043);
const KEEP_COLOR: Color = Color::srgb(0.247, 0.49, 0.227);

#[derive(Clone, Copy)]
enum Trees {
    ToRemove,
    AtRisk,
    ToKeep,
}

const FROM_WORST_TO_BEST: [Trees; 3] = [Trees::ToRemove, Trees::AtRisk, Trees::ToKeep];

impl Trees {
    fn count(self, clearing: &Clearing) -> usize {
        match self {
            Self::ToRemove => clearing.trees_to_remove,
            Self::AtRisk => clearing.trees_at_risk,
            Self::ToKeep => clearing.trees_to_keep,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::ToRemove => "to remove",
            Self::AtRisk => "at risk",
            Self::ToKeep => "to keep",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::ToRemove => REMOVE_COLOR,
            Self::AtRisk => AT_RISK_COLOR,
            Self::ToKeep => KEEP_COLOR,
        }
    }
}

#[derive(Component)]
struct Segment(Trees);

#[derive(Component)]
struct Count(Trees);

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (size_segments, state_counts)
            .run_if(resource_changed::<Clearing>.or_eager(any_match_filter::<Added<Segment>>))
            .after(LandSystems::Drape)
            .after(PanelSystems::Details)
            .before(UiSystems::Prepare),
    );
}

pub(crate) fn spawn_tree_bar(panel: &mut ChildSpawnerCommands) {
    panel.spawn(widget::label("Trees"));
    panel
        .spawn(Node {
            height: px(HEIGHT_PIXELS),
            margin: UiRect::vertical(px(4)),
            column_gap: px(2),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|bar| {
            for trees in FROM_WORST_TO_BEST {
                bar.spawn((
                    Segment(trees),
                    Node {
                        flex_basis: px(0),
                        border_radius: BorderRadius::all(px(RADIUS_PIXELS)),
                        ..default()
                    },
                    BackgroundColor(trees.color()),
                ));
            }
        });
    panel.spawn(widget::spread_row()).with_children(|row| {
        for trees in FROM_WORST_TO_BEST {
            row.spawn((Count(trees), widget::muted_text("")));
        }
    });
}

fn size_segments(clearing: Res<Clearing>, mut segments: Query<(&Segment, &mut Node)>) {
    for (segment, mut node) in &mut segments {
        let count = segment.0.count(&clearing);
        node.flex_grow = f32::from(u16::try_from(count).unwrap_or(u16::MAX));
        // why: an empty segment would still add its gap to the bar
        node.display = shown_if(count > 0);
    }
}

fn state_counts(clearing: Res<Clearing>, mut counts: Query<(&Count, &mut Text)>) {
    for (count, mut text) in &mut counts {
        let trees = count.0;
        text.set_if_neq(Text(format!("{} {}", trees.count(&clearing), trees.name())));
    }
}
