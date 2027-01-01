use crate::{
    debug_info::DebugInfo,
    house::{House, door::Doors, paintable::Installation, roof::Roofs},
    inspect::{selection::Selection, wall_role::WallTypes},
    land::{Land, LandFolder, tree::ClearedPlants},
    ui::{
        icon::Icon,
        popover::{Align, Anchor, Side, Trigger, popover},
        widget::{self, label},
    },
    view::camera::{PlanStyle, View},
};
use bevy::{ecs::system::SystemParam, prelude::*, ui::UiSystems, ui_widgets::Activate};

const MENU_WIDTH_PIXELS: f32 = 232.0;
const MENU_PADDING_PIXELS: f32 = 8.0;

#[derive(Component, Clone, Copy)]
enum Setting {
    Roofs,
    Doors,
    WallTypes,
    Electrics,
    Plumbing,
    ClearedPlants,
    Textures,
    DebugInfo,
}

impl Setting {
    fn is_offered(self, view: View, has_land: bool, house: Option<&House>) -> bool {
        match self {
            Self::Roofs | Self::Doors | Self::WallTypes => view == View::Orbit,
            Self::Plumbing => {
                view == View::Orbit && house.is_some_and(|house| house.plumbing.is_some())
            }
            Self::Electrics => house.is_some_and(|house| house.electrics.is_some()),
            Self::DebugInfo => true,
            Self::ClearedPlants => view == View::Orbit && has_land,
            Self::Textures => view == View::Plan,
        }
    }
}

#[derive(SystemParam)]
struct Settings<'w> {
    roofs: ResMut<'w, Roofs>,
    doors: ResMut<'w, Doors>,
    wall_types: ResMut<'w, WallTypes>,
    selection: ResMut<'w, Selection>,
    cleared: ResMut<'w, ClearedPlants>,
    style: ResMut<'w, PlanStyle>,
    debug_info: ResMut<'w, DebugInfo>,
}

impl Settings<'_> {
    fn is_on(&self, setting: Setting) -> bool {
        match setting {
            Setting::Roofs => *self.roofs == Roofs::Shown,
            Setting::Doors => *self.doors == Doors::Open,
            Setting::WallTypes => *self.wall_types == WallTypes::Shown,
            Setting::Electrics => self.selection.is_of(Installation::Electrics),
            Setting::Plumbing => self.selection.is_of(Installation::Plumbing),
            Setting::ClearedPlants => *self.cleared == ClearedPlants::Hidden,
            Setting::Textures => *self.style == PlanStyle::Textured,
            Setting::DebugInfo => *self.debug_info == DebugInfo::Shown,
        }
    }

    fn toggle(&mut self, setting: Setting) {
        match setting {
            Setting::Roofs => *self.roofs = self.roofs.toggled(),
            Setting::Doors => *self.doors = self.doors.toggled(),
            Setting::WallTypes => self.wall_types.toggle(&mut self.roofs),
            Setting::Electrics => self.selection.toggle(Installation::Electrics),
            Setting::Plumbing => self.selection.toggle(Installation::Plumbing),
            Setting::ClearedPlants => *self.cleared = self.cleared.toggled(),
            Setting::Textures => *self.style = self.style.toggled(),
            Setting::DebugInfo => *self.debug_info = self.debug_info.toggled(),
        }
    }
}

pub fn plugin(app: &mut App) {
    let is_new = any_match_filter::<Added<Setting>>;
    app.add_observer(toggle_setting).add_systems(
        // why: after Update, where keys switch the same settings and the land is loaded
        PostUpdate,
        (
            offer_switches.run_if(
                resource_changed::<View>
                    .or_eager(resource_changed::<LandFolder>)
                    .or_eager(resource_exists_and_changed::<House>)
                    .or_eager(is_new),
            ),
            check_switches.run_if(
                resource_changed::<Roofs>
                    .or_eager(resource_changed::<Doors>)
                    .or_eager(resource_changed::<WallTypes>)
                    .or_eager(resource_changed::<Selection>)
                    .or_eager(resource_changed::<ClearedPlants>)
                    .or_eager(resource_changed::<PlanStyle>)
                    .or_eager(resource_changed::<DebugInfo>)
                    .or_eager(is_new),
            ),
        )
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

pub(super) fn show_button() -> impl Bundle {
    (
        Anchor,
        Node::default(),
        children![
            (
                Trigger,
                widget::bar_button(),
                children![
                    widget::icon(Icon::Layers),
                    label("Show"),
                    widget::icon(Icon::ChevronDown),
                ],
            ),
            (
                popover(Side::Below, Align::Left, MENU_WIDTH_PIXELS),
                children![switches()],
            ),
        ],
    )
}

fn switches() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::horizontal(px(MENU_PADDING_PIXELS)),
            ..default()
        },
        children![
            (Setting::Roofs, widget::switch("Roofs", "H")),
            (Setting::Doors, widget::switch("Open doors", "O")),
            (Setting::WallTypes, widget::switch("Wall types", "W")),
            (Setting::Electrics, widget::switch("Electrics", "E")),
            (Setting::Plumbing, widget::switch("Water and sewage", "U")),
            (
                Setting::ClearedPlants,
                widget::switch("Hide cleared plants", "C"),
            ),
            (Setting::Textures, widget::switch("Textures", "T")),
            (Setting::DebugInfo, widget::switch("Debug info", "M")),
        ],
    )
}

fn toggle_setting(activated: On<Activate>, switches: Query<&Setting>, mut settings: Settings) {
    if let Ok(setting) = switches.get(activated.entity) {
        settings.toggle(*setting);
    }
}

fn offer_switches(
    view: Res<View>,
    land: Option<Res<Land>>,
    house: Option<Res<House>>,
    mut switches: Query<(&Setting, &mut Node)>,
) {
    for (setting, mut node) in &mut switches {
        let is_offered = setting.is_offered(*view, land.is_some(), house.as_deref());
        node.display = widget::shown_if(is_offered);
    }
}

fn check_switches(settings: Settings, switches: Query<(Entity, &Setting)>, mut commands: Commands) {
    for (entity, setting) in &switches {
        widget::check(&mut commands, entity, settings.is_on(*setting));
    }
}
