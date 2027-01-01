use crate::{
    house::{House, paintable::Paintable},
    inspect::{
        selection::{Deselect, Selection},
        wall_role::WallTypes,
    },
    land::{Land, LandSystems, offer::Offer},
    ui::{
        icon::Icon,
        tabs,
        widget::{self, FontSize},
    },
    view::camera::View,
};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    ui::{UiGlobalTransform, UiSystems},
    ui_widgets::Activate,
    window::RequestRedraw,
};

const WIDTH_PIXELS: f32 = 288.0;
// why: keeps the help button below the panel free
const LARGEST_HEIGHT_PERCENT: f32 = 90.0;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum PanelState {
    #[default]
    Open,
    Closed,
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum HouseTab {
    #[default]
    Costs,
    Land,
    Listing,
}

// why: the panel shows one page at a time, and each feature fills the pages it knows
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Closed,
    House(HouseTab),
    WallTypes,
    Part(Paintable),
}

impl Page {
    fn of(
        selection: &Selection,
        are_wall_types_visible: bool,
        state: PanelState,
        tab: HouseTab,
        tabs: &[(HouseTab, &str)],
    ) -> Self {
        if let Some(part) = selection.0 {
            return Self::Part(part);
        }
        if are_wall_types_visible {
            return Self::WallTypes;
        }
        match state {
            PanelState::Closed => Self::Closed,
            PanelState::Open if tabs.iter().any(|(shown, _)| *shown == tab) => Self::House(tab),
            PanelState::Open => Self::House(HouseTab::default()),
        }
    }
}

fn house_tabs(has_land: bool, has_offer: bool) -> Vec<(HouseTab, &'static str)> {
    [
        (HouseTab::Costs, "Costs", true),
        (HouseTab::Land, "Land", has_land),
        (HouseTab::Listing, "Listing", has_land && has_offer),
    ]
    .into_iter()
    .filter_map(|(tab, name, is_shown)| is_shown.then_some((tab, name)))
    .collect()
}

// why: features add their sections to the page in this order, from top to bottom
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum PanelSystems {
    Rebuild,
    Header,
    Tabs,
    Choices,
    Details,
    Summary,
}

#[derive(Message)]
struct RebuildPanel;

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct Body;

#[derive(Component, Clone, Copy)]
pub(crate) enum PanelButton {
    Open,
    Close,
    Deselect,
    HideWallTypes,
}

impl PanelButton {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "Open the panel",
            Self::Close => "Close the panel",
            Self::Deselect => "Deselect",
            Self::HideWallTypes => "Hide the wall types",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Open | Self::Close => Icon::Panel,
            Self::Deselect | Self::HideWallTypes => Icon::Close,
        }
    }
}

// why: systems with this parameter do not run while there is no panel
#[derive(SystemParam)]
pub(crate) struct PanelBody<'w, 's> {
    body: Single<'w, 's, Entity, With<Body>>,
    panel: Single<'w, 's, &'static mut Node, With<Panel>>,
    commands: Commands<'w, 's>,
}

impl PanelBody<'_, '_> {
    pub(crate) fn fill(&mut self, fill: impl FnOnce(&mut ChildSpawnerCommands)) {
        self.commands.entity(*self.body).with_children(fill);
    }

    pub(crate) fn widen(&mut self, pixels: f32) {
        self.panel.width = px(pixels);
    }
}

#[derive(SystemParam)]
pub(crate) struct OpenPanel<'w, 's> {
    page: Res<'w, Page>,
    panels: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<Panel>>,
}

impl OpenPanel<'_, '_> {
    pub(crate) fn left_edge(&self) -> Option<f32> {
        if *self.page == Page::Closed {
            return None;
        }
        let (node, transform) = self.panels.iter().next()?;
        let left = transform.translation.x - node.size().x / 2.0;
        Some(left * node.inverse_scale_factor())
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<PanelState>()
        .insert_resource(Page::Closed)
        .add_message::<RebuildPanel>()
        .add_observer(activate)
        .configure_sets(
            PostUpdate,
            (
                PanelSystems::Rebuild,
                PanelSystems::Header,
                PanelSystems::Tabs,
                PanelSystems::Choices,
                PanelSystems::Details,
                PanelSystems::Summary,
            )
                .chain()
                .run_if(on_message::<RebuildPanel>)
                .after(Deselect)
                .after(LandSystems::Drape)
                .before(widget::Style)
                .before(UiSystems::Prepare),
        )
        .add_systems(
            PostUpdate,
            (
                rebuild.in_set(PanelSystems::Rebuild),
                show_house_tabs.in_set(PanelSystems::Tabs),
            ),
        );
    tabs::add_tabs::<HouseTab>(app);
    rebuild_on_change::<Selection>(app);
    rebuild_on_change::<WallTypes>(app);
    rebuild_on_change::<View>(app);
    rebuild_on_change::<PanelState>(app);
    rebuild_on_change::<HouseTab>(app);
    rebuild_on_change::<House>(app);
    rebuild_on_change::<Land>(app);
    rebuild_on_change::<Offer>(app);
}

pub(crate) fn rebuild_on_change<R: Resource>(app: &mut App) {
    app.add_systems(
        PostUpdate,
        request_rebuild
            .run_if(resource_changed_or_removed::<R>)
            .after(Deselect)
            .before(PanelSystems::Rebuild),
    );
}

fn request_rebuild(mut requests: MessageWriter<RebuildPanel>) {
    requests.write(RebuildPanel);
}

pub(crate) fn spawn_header(
    panel: &mut ChildSpawnerCommands,
    name: &str,
    description: &str,
    button: PanelButton,
) {
    spawn_header_of_size(panel, name, description, button, FontSize::Title);
}

pub(crate) fn spawn_header_of_size(
    panel: &mut ChildSpawnerCommands,
    name: &str,
    description: &str,
    button: PanelButton,
    size: FontSize,
) {
    panel
        .spawn(Node {
            align_items: AlignItems::FlexStart,
            justify_content: JustifyContent::SpaceBetween,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|row| {
            row.spawn(widget::header_of_size(name, description, size));
            row.spawn((
                button,
                AccessibleLabel::new(button.name()),
                widget::icon_button(button.icon()),
            ));
        });
}

fn rebuild(
    selection: Res<Selection>,
    wall_types: Res<WallTypes>,
    view: Res<View>,
    state: Res<PanelState>,
    tab: Res<HouseTab>,
    house: Option<Res<House>>,
    land: Option<Res<Land>>,
    offer: Option<Res<Offer>>,
    mut page: ResMut<Page>,
    previous: Query<Entity, With<Panel>>,
    scrolled: Query<&ScrollPosition, With<Body>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let next = Page::of(
        &selection,
        wall_types.are_visible_in(*view),
        *state,
        *tab,
        &house_tabs(land.is_some(), offer.is_some()),
    );
    // why: a new finish changes the house and rebuilds the same page, which must not lose its place
    let is_same_page = *page == next && house.is_some_and(|house| house.is_changed());
    let position = scrolled
        .iter()
        .next()
        .filter(|_| is_same_page)
        .cloned()
        .unwrap_or_default();
    page.set_if_neq(next);

    widget::clear(&previous, &mut commands, &mut redraw);
    if next == Page::Closed {
        widget::spawn_bar(&mut commands, (Panel, Body), widget::top_right(), |_| {});
        return;
    }
    let place = Node {
        max_height: vh(LARGEST_HEIGHT_PERCENT),
        ..widget::top_right()
    };
    widget::spawn_card(&mut commands, Panel, place, WIDTH_PIXELS, |card| {
        widget::spawn_scroll_area(card, auto(), position, |area| {
            let body = area.target_entity();
            area.commands().entity(body).insert(Body);
        });
    });
}

fn show_house_tabs(
    page: Res<Page>,
    land: Option<Res<Land>>,
    offer: Option<Res<Offer>>,
    mut body: PanelBody,
) {
    let Page::House(current) = *page else {
        return;
    };
    let shown = house_tabs(land.is_some(), offer.is_some());
    if shown.len() > 1 {
        body.fill(|panel| tabs::spawn_tabs(panel, current, &shown));
    }
}

fn activate(
    activated: On<Activate>,
    buttons: Query<&PanelButton>,
    mut state: ResMut<PanelState>,
    mut selection: ResMut<Selection>,
    mut wall_types: ResMut<WallTypes>,
) {
    match buttons.get(activated.entity) {
        Ok(PanelButton::Open) => *state = PanelState::Open,
        Ok(PanelButton::Close) => *state = PanelState::Closed,
        Ok(PanelButton::Deselect) => selection.0 = None,
        Ok(PanelButton::HideWallTypes) => *wall_types = WallTypes::Hidden,
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(
        selection: Option<Paintable>,
        state: PanelState,
        tab: HouseTab,
        has_land: bool,
    ) -> Page {
        Page::of(
            &Selection(selection),
            false,
            state,
            tab,
            &house_tabs(has_land, false),
        )
    }

    #[test]
    fn a_selected_part_shows_even_in_a_closed_panel() {
        let floor = Paintable::Floor(0);
        let shown = page(Some(floor), PanelState::Closed, HouseTab::Costs, true);
        assert_eq!(shown, Page::Part(floor));
        let after = page(None, PanelState::Closed, HouseTab::Costs, true);
        assert_eq!(after, Page::Closed);
    }

    #[test]
    fn a_tab_without_content_falls_back_to_the_costs() {
        for (tab, has_land, expected) in [
            (HouseTab::Land, true, HouseTab::Land),
            (HouseTab::Land, false, HouseTab::Costs),
            (HouseTab::Listing, true, HouseTab::Costs),
        ] {
            let shown = page(None, PanelState::Open, tab, has_land);
            assert_eq!(shown, Page::House(expected));
        }
    }
}
