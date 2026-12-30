use crate::{
    inspect::selection::{ClickMode, Deselect, Selection},
    land::{
        Ground, Land, LandRoot, LandSystems,
        edit::TreeEdits,
        grading::Soil,
        offer::Offer,
        site::{FLOOR_STEP_METERS, Fit, HousePlace, Site, TOOLS, TURN_DEGREES},
        tree::{ClearedPlants, Clearing},
    },
    ui::{
        link,
        widget::{self, grouped, label, muted_text, shown_if},
    },
    view::camera::View,
};
use bevy::{
    ecs::system::SystemParam, prelude::*, ui::UiSystems, ui_widgets::Activate,
    window::RequestRedraw,
};

const FACTS_WIDTH_PIXELS: f32 = 224.0;

#[derive(Component)]
struct LandCard;

#[derive(Component)]
struct OnlyIf(Fit);

#[derive(Component)]
struct HintRow;

#[derive(Component)]
struct HintText;

#[derive(Component)]
struct UndoRow;

#[derive(Component, Clone, Copy)]
enum Control {
    Toggle(ClickMode),
    HideCleared,
    Turn(f32),
    RaiseFloor(f32),
    FollowGround,
    Undo,
}

#[derive(Component, Clone, Copy)]
enum Fact {
    WallsToBoundary,
    TreesToRemove,
    TreesAtRisk,
    TreesToKeep,
    Bushes,
    Soil,
    Driveway,
    Floor,
}

#[derive(SystemParam)]
struct Plan<'w> {
    land: Res<'w, Land>,
    ground: Res<'w, Ground>,
    place: Res<'w, HousePlace>,
    clearing: Res<'w, Clearing>,
}

impl Plan<'_> {
    fn text(&self, fact: Fact) -> String {
        match fact {
            Fact::WallsToBoundary => {
                format!("{:.1} m", self.place.walls_to_boundary(&self.land.parcel))
            }
            Fact::TreesToRemove => self.clearing.trees_to_remove.to_string(),
            Fact::TreesAtRisk => self.clearing.trees_at_risk.to_string(),
            Fact::TreesToKeep => self.clearing.trees_to_keep.to_string(),
            Fact::Bushes => format!("{} m²", self.clearing.bush_square_meters),
            Fact::Soil => {
                let Soil { dig, fill } = self.ground.soil;
                format!("{dig:.0} / {fill:.0} m³")
            }
            Fact::Driveway => match self.ground.driveway() {
                Some(driveway) => format!(
                    "{:.0} m, slope {:.0} %",
                    driveway.length(),
                    driveway.slope_percent().abs()
                ),
                None if self.land.survey.road_edges.is_empty() => "No road beside it".into(),
                None => "None".into(),
            },
            Fact::Floor => format!("{:.1} m", self.place.floor()),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(activate)
        .add_observer(spawn)
        .add_observer(remove)
        .add_systems(
            PostUpdate,
            (
                show_cards.run_if(
                    resource_changed::<Selection>
                        .or_eager(resource_changed::<View>)
                        .or_eager(any_match_filter::<Added<LandCard>>),
                ),
                (state_facts, show_fit).run_if(
                    resource_exists_and_changed::<HousePlace>
                        .or_eager(resource_exists_and_changed::<Ground>)
                        .or_eager(resource_changed::<Clearing>),
                ),
                check_controls.run_if(
                    resource_changed::<ClickMode>
                        .or_eager(resource_changed::<ClearedPlants>)
                        .or_eager(resource_exists_and_changed::<Site>),
                ),
                guide_mode.run_if(
                    resource_changed::<ClickMode>
                        .or_eager(resource_changed::<TreeEdits>)
                        .or_eager(any_match_filter::<Added<LandCard>>),
                ),
            )
                .run_if(resource_exists::<HousePlace>)
                .after(Deselect)
                .after(LandSystems::Drape)
                .before(widget::Style)
                .before(UiSystems::Prepare),
        );
}

fn spawn(_: On<Add<LandRoot>>, land: Res<Land>, offer: Option<Res<Offer>>, mut commands: Commands) {
    let hidden = |corner| Node {
        display: Display::None,
        ..corner
    };
    widget::spawn_card(
        &mut commands,
        LandCard,
        hidden(widget::top_right()),
        FACTS_WIDTH_PIXELS,
        |card| fill_with_facts(card, &land),
    );
    if let Some(offer) = offer {
        let beside_facts = Node {
            right: px(widget::SCREEN_EDGE_PIXELS + FACTS_WIDTH_PIXELS + widget::GAP_PIXELS),
            ..widget::top_right()
        };
        widget::spawn_card(
            &mut commands,
            LandCard,
            hidden(beside_facts),
            widget::NARROW_CARD_PIXELS,
            |card| fill_with_offer(card, &offer, land.parcel.area()),
        );
    }
    widget::spawn_card(
        &mut commands,
        LandCard,
        hidden(widget::bottom_left()),
        widget::NARROW_CARD_PIXELS,
        fill_with_controls,
    );
}

fn remove(_: On<Remove<LandRoot>>, cards: Query<Entity, With<LandCard>>, mut commands: Commands) {
    for card in &cards {
        commands.entity(card).despawn();
    }
}

fn fill_with_facts(card: &mut ChildSpawnerCommands, land: &Land) {
    card.spawn(widget::header(
        "Land",
        &format!("Scan of {}", land.survey.scan_year),
    ));
    card.spawn(widget::separator());
    card.spawn(widget::value_row("Parcel", &land.survey.parcel));
    // why: the warning takes the row of the distance, so the rows below it stay in place
    card.spawn((
        OnlyIf(Fit::Outside),
        widget::spread_row(),
        children![widget::warning("House crosses the boundary")],
    ));
    for (name, fact) in [
        ("Walls to boundary", Fact::WallsToBoundary),
        ("Trees to remove", Fact::TreesToRemove),
        ("Trees at risk", Fact::TreesAtRisk),
        ("Trees to keep", Fact::TreesToKeep),
        ("Bushes to clear", Fact::Bushes),
        ("Soil to dig / fill", Fact::Soil),
        ("Driveway", Fact::Driveway),
        ("Floor above sea", Fact::Floor),
    ] {
        let mut row = card.spawn(fact_row(name, fact));
        if matches!(fact, Fact::WallsToBoundary) {
            row.insert(OnlyIf(Fit::Inside));
        }
    }
}

fn fill_with_offer(card: &mut ChildSpawnerCommands, offer: &Offer, square_meters: f32) {
    card.spawn(widget::spread_row()).with_children(|row| {
        let updated = format!("Updated {}", offer.updated);
        row.spawn(widget::header("For sale", &updated));
        link::spawn_link(row, "offer of the land", Some(&offer.link));
    });
    card.spawn(widget::separator());
    let price = format!("€{}", grouped(offer.price));
    card.spawn(widget::value_row("Price", &price));
    let per_meter = format!("€{:.2}", offer.price / square_meters);
    card.spawn(widget::value_row("Price per m²", &per_meter));
    for (name, value) in &offer.details {
        card.spawn(widget::value_row(name, value));
    }
}

fn fact_row(name: &str, fact: Fact) -> impl Bundle {
    (
        widget::spread_row(),
        children![muted_text(name), (fact, label(""))],
    )
}

fn fill_with_controls(card: &mut ChildSpawnerCommands) {
    card.spawn(widget::title("House on the land"));
    card.spawn((
        Control::HideCleared,
        widget::switch("Hide cleared plants", "C"),
    ));
    for tool in TOOLS {
        card.spawn((
            Control::Toggle(tool.mode),
            widget::switch(tool.name, tool.key_name),
        ));
    }
    let turn = (
        widget::button_group(),
        children![
            (Control::Turn(-TURN_DEGREES), widget::small_button("−5°")),
            (Control::Turn(TURN_DEGREES), widget::small_button("+5°")),
        ],
    );
    card.spawn(widget::field("Turn", "Q R", turn));
    let floor = (
        widget::button_group(),
        children![
            (
                Control::RaiseFloor(-FLOOR_STEP_METERS),
                widget::small_button("−")
            ),
            (
                Control::RaiseFloor(FLOOR_STEP_METERS),
                widget::small_button("+")
            ),
            (Control::FollowGround, widget::small_button("Auto")),
        ],
    );
    card.spawn(widget::field("Floor", "↑ ↓", floor));
    card.spawn((UndoRow, Control::Undo, widget::key_button("Undo", "Z")));
    card.spawn((
        HintRow,
        widget::spread_row(),
        children![(HintText, muted_text(""))],
    ));
}

fn activate(
    activated: On<Activate>,
    controls: Query<&Control>,
    place: Option<Res<HousePlace>>,
    site: Option<ResMut<Site>>,
    mut mode: ResMut<ClickMode>,
    mut cleared: ResMut<ClearedPlants>,
    mut edits: ResMut<TreeEdits>,
) {
    let Ok(control) = controls.get(activated.entity) else {
        return;
    };
    let Some((place, mut site)) = place.zip(site) else {
        return;
    };
    match *control {
        Control::Toggle(toggled) => mode.toggle(toggled),
        Control::HideCleared => *cleared = cleared.toggled(),
        Control::Turn(degrees) => site.turn(degrees),
        Control::RaiseFloor(meters) => site.raise_floor(&place, meters),
        Control::FollowGround => site.floor = None,
        Control::Undo => edits.undo_last(&mut site),
    }
}

// why: a selected part shows its own cards in the same corners
fn show_cards(
    view: Res<View>,
    selection: Res<Selection>,
    mut cards: Query<&mut Node, With<LandCard>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let is_shown = *view == View::Orbit && selection.0.is_none();
    for mut card in &mut cards {
        card.display = shown_if(is_shown);
    }
    redraw.write(RequestRedraw);
}

fn state_facts(plan: Plan, mut facts: Query<(&Fact, &mut Text)>) {
    for (fact, mut text) in &mut facts {
        text.set_if_neq(Text(plan.text(*fact)));
    }
}

fn show_fit(land: Res<Land>, place: Res<HousePlace>, mut rows: Query<(&OnlyIf, &mut Node)>) {
    let fit = place.fit(&land.parcel);
    for (only_if, mut row) in &mut rows {
        row.display = shown_if(only_if.0 == fit);
    }
}

fn check_controls(
    mode: Res<ClickMode>,
    cleared: Res<ClearedPlants>,
    site: Res<Site>,
    controls: Query<(Entity, &Control)>,
    mut commands: Commands,
) {
    for (entity, control) in &controls {
        let is_checked = match control {
            Control::Toggle(switched) => *switched == *mode,
            Control::HideCleared => *cleared == ClearedPlants::Hidden,
            Control::FollowGround => site.floor.is_none(),
            Control::Turn(_) | Control::RaiseFloor(_) | Control::Undo => continue,
        };
        widget::check(&mut commands, entity, is_checked);
    }
}

// why: there is room for one row, and whoever can undo an edit already knows how to edit
fn guide_mode(
    mode: Res<ClickMode>,
    edits: Res<TreeEdits>,
    mut undo: Single<&mut Node, With<UndoRow>>,
    mut row: Single<&mut Node, (With<HintRow>, Without<UndoRow>)>,
    mut text: Single<&mut Text, With<HintText>>,
) {
    let can_undo = *mode == ClickMode::EditTrees && !edits.is_empty();
    undo.display = shown_if(can_undo);
    let hint = TOOLS.iter().find(|tool| tool.mode == *mode);
    row.display = shown_if(hint.is_some() && !can_undo);
    text.set_if_neq(Text(hint.map_or("", |tool| tool.hint).into()));
}
