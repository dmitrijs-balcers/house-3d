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
use bevy::{input::common_conditions::input_just_pressed, prelude::*};

const UNDO_KEY: KeyCode = KeyCode::KeyZ;
const ADDED_TREE_HEIGHT_METERS: f32 = 15.0;
const ADDED_TREE_CROWN_METERS: f32 = 5.0;
const ADDED_TREE_CROWN_START_METERS: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum TreeEdit {
    MarkedGone(Vec2),
    Deleted(Tree),
    Added(Tree),
}

#[derive(Resource, Default)]
pub(crate) struct TreeEdits(Vec<TreeEdit>);

impl TreeEdits {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn undo_last(&mut self, site: &mut Site) {
        if let Some(edit) = self.0.pop() {
            site.undo(edit);
        }
    }
}

impl Site {
    fn add_tree(&mut self, at: Vec2) -> TreeEdit {
        let tree = Tree {
            at,
            height: ADDED_TREE_HEIGHT_METERS,
            crown: ADDED_TREE_CROWN_METERS,
            crown_start: ADDED_TREE_CROWN_START_METERS,
        };
        self.added_trees.push(tree);
        TreeEdit::Added(tree)
    }

    fn remove_tree(&mut self, at: Vec2) -> TreeEdit {
        if let Some(number) = self.added_trees.iter().position(|tree| tree.at == at) {
            TreeEdit::Deleted(self.added_trees.remove(number))
        } else {
            self.gone_trees.push(at);
            TreeEdit::MarkedGone(at)
        }
    }

    fn undo(&mut self, edit: TreeEdit) {
        match edit {
            TreeEdit::MarkedGone(at) => self.gone_trees.retain(|&gone| gone != at),
            TreeEdit::Deleted(tree) => self.added_trees.push(tree),
            TreeEdit::Added(added) => self.added_trees.retain(|&tree| tree != added),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<TreeEdits>()
        .add_observer(choose_entry.run_if(resource_equals(ClickMode::ChooseEntry)))
        .add_observer(forget_edits)
        .add_observer(edit_tree.run_if(resource_equals(ClickMode::EditTrees)))
        .add_systems(
            Update,
            undo.run_if(resource_equals(ClickMode::EditTrees))
                .run_if(input_just_pressed(UNDO_KEY)),
        );
}

// why: undoing an edit of one land would change the trees of another
fn forget_edits(_: On<Remove<LandRoot>>, mut edits: ResMut<TreeEdits>) {
    edits.0.clear();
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
    mut edits: ResMut<TreeEdits>,
) {
    let Some(clicked) = clicked_in_view(&click, &interface, &press) else {
        return;
    };
    if let Ok(tree) = trees.get(clicked) {
        edits.0.push(site.remove_tree(tree.at));
        return;
    }
    if lands.contains(clicked)
        && let Some(hit) = click.hit.position
    {
        edits.0.push(site.add_tree((place.to_land * hit).xz()));
    }
}

fn undo(mut edits: ResMut<TreeEdits>, mut site: ResMut<Site>) {
    if !edits.is_empty() {
        edits.undo_last(&mut site);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_of_trees_are_undone_one_by_one() {
        let surveyed = Vec2::new(3.0, 4.0);
        let mut site = Site::default();
        let mut edits = TreeEdits::default();
        let mut states = vec![site.clone()];
        edits.0.push(site.remove_tree(surveyed));
        states.push(site.clone());
        edits.0.push(site.add_tree(Vec2::ONE));
        states.push(site.clone());
        edits.0.push(site.remove_tree(Vec2::ONE));

        assert_eq!(site.gone_trees, [surveyed]);
        assert_eq!(site.added_trees.len(), 0);
        for state in states.into_iter().rev() {
            edits.undo_last(&mut site);
            assert_eq!(site, state);
        }
        assert!(edits.is_empty());
    }
}
