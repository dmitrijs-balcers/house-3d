use crate::{
    inspect::selection::{ClickMode, clicked_in_view},
    land::{
        Ground, Land, LandRoot, road,
        site::{HousePlace, Site},
        survey::Tree,
        tree::LandTree,
    },
    view::press::Press,
};
use bevy::prelude::*;

const ADDED_TREE_HEIGHT_METERS: f32 = 15.0;
const ADDED_TREE_CROWN_METERS: f32 = 5.0;
const ADDED_TREE_CROWN_START_METERS: f32 = 4.0;

impl Site {
    fn add_tree(&mut self, at: Vec2) {
        self.added_trees.push(Tree {
            at,
            height: ADDED_TREE_HEIGHT_METERS,
            crown: ADDED_TREE_CROWN_METERS,
            crown_start: ADDED_TREE_CROWN_START_METERS,
        });
    }

    fn remove_tree(&mut self, at: Vec2) {
        if let Some(number) = self.added_trees.iter().position(|tree| tree.at == at) {
            self.added_trees.remove(number);
        } else {
            self.gone_trees.push(at);
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(choose_entry.run_if(resource_equals(ClickMode::ChooseEntry)))
        .add_observer(edit_tree.run_if(resource_equals(ClickMode::EditTrees)));
}

// why: trees and houses may hide the road edge, so a click goes through them to the ground
fn choose_entry(
    click: On<PointerClick>,
    interface: Query<(), With<Node>>,
    press: Res<Press>,
    camera: Single<(&Camera, &Transform)>,
    land: Res<Land>,
    ground: Res<Ground>,
    place: Res<HousePlace>,
    mut site: ResMut<Site>,
) {
    if clicked_in_view(&click, &interface, &press).is_none() {
        return;
    }
    let entry = place
        .point_under(click.pointer.position, *camera, &ground.graded)
        .and_then(|point| road::nearest_entry(&land.survey.road_edges, point));
    if entry.is_some() && entry != site.driveway_entry {
        site.driveway_entry = entry;
    }
}

fn edit_tree(
    click: On<PointerClick>,
    interface: Query<(), With<Node>>,
    press: Res<Press>,
    trees: Query<&LandTree>,
    lands: Query<(), With<LandRoot>>,
    place: Res<HousePlace>,
    mut site: ResMut<Site>,
) {
    let Some(clicked) = clicked_in_view(&click, &interface, &press) else {
        return;
    };
    if let Ok(tree) = trees.get(clicked) {
        site.remove_tree(tree.at);
        return;
    }
    if lands.contains(clicked)
        && let Some(hit) = click.hit.position
    {
        site.add_tree((place.to_land * hit).xz());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_surveyed_tree_is_remembered_as_gone() {
        let surveyed = Vec2::new(3.0, 4.0);
        let mut site = Site::default();
        site.remove_tree(surveyed);
        site.add_tree(Vec2::ONE);
        assert_eq!(site.added_trees.len(), 1);
        site.remove_tree(Vec2::ONE);
        assert_eq!(site.gone_trees, [surveyed]);
        assert_eq!(site.added_trees.len(), 0);
    }
}
