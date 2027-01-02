use crate::{
    elevation,
    geometry::placement::at_level,
    house::House,
    panel::{OpenPanel, PanelSystems},
    ui::{icon::Icon, tooltip::spawn_tooltip_above, widget},
    view::{
        camera::{CameraSystems, View},
        flight::Flight,
        orbit::Orbit,
    },
};
use bevy::{
    ecs::system::SystemParam, input::common_conditions::input_just_pressed, prelude::*,
    ui_widgets::Activate,
};

const FIT_KEY: KeyCode = KeyCode::KeyA;
// why: as high as the bars at the top and the bottom, which would cover the house otherwise
const MARGIN_PIXELS: f32 = 64.0;
// why: in a small window the margin and the panel would leave no room for the house
const LEAST_SHARE_OF_SCREEN: f32 = 0.4;

#[derive(Component)]
struct FitButton;

#[derive(SystemParam)]
struct Fit<'w, 's> {
    house: Option<Res<'w, House>>,
    view: Res<'w, View>,
    panel: OpenPanel<'w, 's>,
    camera: Single<'w, 's, (&'static Camera, &'static mut Orbit)>,
    flight: ResMut<'w, Flight>,
}

impl Fit<'_, '_> {
    fn goal(&self) -> Option<Orbit> {
        let (camera, orbit) = &*self.camera;
        let corners = corners_of(self.house.as_deref()?, *self.view)?;
        let screen = camera.logical_viewport_size()?;
        let area = free_area(screen, self.panel.left_edge());
        orbit.fitted(&corners, area, screen, *self.view)
    }

    fn start(&mut self) {
        if let Some(goal) = self.goal() {
            let (_, orbit) = &*self.camera;
            self.flight.start(orbit, goal, *self.view);
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(fit_on_click)
        .add_systems(
            Update,
            fit_on_key
                .run_if(input_just_pressed(FIT_KEY))
                .after(CameraSystems::Control)
                .before(CameraSystems::Fly),
        )
        .add_systems(
            PostUpdate,
            frame_wall
                .run_if(resource_changed::<View>)
                // why: the page of the wall may close as its drawing opens, and the card of the next page has no size yet
                .after(PanelSystems::Turn)
                .before(PanelSystems::Rebuild)
                .before(CameraSystems::Place),
        );
}

pub(crate) fn spawn(bar: &mut ChildSpawnerCommands) {
    bar.spawn((
        FitButton,
        AccessibleLabel::new("Show everything"),
        widget::bar_button(),
    ))
    .with_children(|button| {
        button.spawn(widget::icon(Icon::Fit));
        // why: a longer name would reach past the left edge of the screen
        spawn_tooltip_above(button, "Show all", Some("A"));
    });
}

// why: a flight from a place in the house to a drawing of a wall would cross nothing that means anything
fn frame_wall(mut fit: Fit) {
    if let View::Wall { .. } = *fit.view
        && let Some(goal) = fit.goal()
    {
        let (_, orbit) = &mut *fit.camera;
        **orbit = goal;
    }
}

fn fit_on_key(mut fit: Fit) {
    fit.start();
}

fn fit_on_click(activated: On<Activate>, buttons: Query<(), With<FitButton>>, mut fit: Fit) {
    if buttons.contains(activated.entity) {
        fit.start();
    }
}

fn corners_of(house: &House, view: View) -> Option<Vec<Vec3>> {
    match view {
        View::Orbit | View::Plan => corners_of_house(house),
        View::Wall { wall, side } => {
            let area = elevation::area_of(house, wall, side)?;
            let corners = [area.min, area.max].map(|corner| at_level(corner, 0.0));
            Some(corners.to_vec())
        }
    }
}

fn corners_of_house(house: &House) -> Option<Vec<Vec3>> {
    let bounds = house.bounds()?;
    // why: the house stands with its center at the origin of the world
    let center = house.center();
    let (low, high, top) = (bounds.min - center, bounds.max - center, house.top());
    let corner = |plan: Vec2, height| Vec3::new(plan.x, height, plan.y);
    Some(vec![
        corner(low, 0.0),
        corner(low, top),
        corner(high, 0.0),
        corner(high, top),
        corner(low.with_x(high.x), 0.0),
        corner(low.with_x(high.x), top),
        corner(high.with_x(low.x), 0.0),
        corner(high.with_x(low.x), top),
    ])
}

fn free_area(screen: Vec2, panel_left: Option<f32>) -> Rect {
    let free = Vec2::new(panel_left.unwrap_or(screen.x), screen.y);
    let margin = Vec2::splat(MARGIN_PIXELS);
    let farthest = (free - margin).max(screen * LEAST_SHARE_OF_SCREEN);
    let nearest = margin.min(farthest / 4.0);
    Rect::from_corners(nearest, farthest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{house, house::opening::Side};

    #[test]
    fn the_house_gets_the_space_between_the_bars_and_beside_the_panel() {
        let screen = Vec2::new(1280.0, 800.0);
        for (panel_left, right) in [(None, 1216.0), (Some(980.0), 916.0)] {
            let area = free_area(screen, panel_left);
            assert_eq!(area, Rect::new(64.0, 64.0, right, 736.0));
        }
        let narrow = free_area(Vec2::new(320.0, 100.0), Some(20.0));
        assert!(
            narrow.width() > 90.0 && narrow.height() > 25.0,
            "{narrow:?}"
        );
    }

    #[test]
    fn a_wall_is_fitted_by_its_drawing_and_a_missing_wall_by_nothing() {
        let house = house::askersund();
        let corners = |wall| {
            let side = Side::Left;
            corners_of(&house, View::Wall { wall, side })
        };
        let found = corners(0).unwrap();
        let half_wall = house.walls[0].length() / 2.0;
        assert!(found.iter().all(|corner| corner.x.abs() > half_wall - 1e-3));
        assert!(found.iter().all(|corner| corner.x.abs() < half_wall + 1.5));
        assert!(found.iter().all(|corner| corner.y == 0.0));
        assert_eq!(corners(house.walls.len()), None);
    }

    #[test]
    fn the_corners_reach_from_the_floor_to_the_ridge_around_the_origin() {
        let house = house::askersund();
        let corners = corners_of(&house, View::Orbit).unwrap();
        let size = house.bounds().unwrap().size();
        let area = Rect::from_center_size(Vec2::ZERO, size + 0.001);
        for corner in &corners {
            assert!(area.contains(corner.xz()), "{corner} in {area:?}");
        }
        assert!(
            corners
                .iter()
                .any(|corner| corner.x < 0.0 && corner.z < 0.0)
        );
        let highest = corners.iter().map(|corner| corner.y).reduce(f32::max);
        assert!(
            highest.is_some_and(|top| (3.5..8.0).contains(&top)),
            "{highest:?}"
        );
    }
}
