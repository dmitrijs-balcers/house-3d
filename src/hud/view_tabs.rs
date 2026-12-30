use crate::{ui::widget, view::camera::View};
use bevy::{prelude::*, ui::UiSystems, ui_widgets::Activate};

#[derive(Component)]
struct ViewTab(View);

pub fn plugin(app: &mut App) {
    app.add_observer(show_view).add_systems(
        // why: after Update, where a key switches the same view
        PostUpdate,
        check_tabs
            .run_if(resource_changed::<View>.or_eager(any_match_filter::<Added<ViewTab>>))
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

pub(super) fn view_tabs() -> impl Bundle {
    (
        widget::tab_list(),
        children![
            (ViewTab(View::Orbit), widget::tab("3D")),
            (ViewTab(View::Plan), widget::tab("Plan")),
        ],
    )
}

fn show_view(activated: On<Activate>, tabs: Query<&ViewTab>, mut view: ResMut<View>) {
    if let Ok(tab) = tabs.get(activated.entity) {
        view.set_if_neq(tab.0);
    }
}

fn check_tabs(view: Res<View>, tabs: Query<(Entity, &ViewTab)>, mut commands: Commands) {
    for (entity, tab) in &tabs {
        widget::check(&mut commands, entity, tab.0 == *view);
    }
}
