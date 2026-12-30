use crate::ui::widget;
use bevy::{ecs::component::Mutable, prelude::*, ui::Checked, ui_widgets::Activate};

#[derive(Component)]
struct TabOf<T: Send + Sync + 'static>(T);

pub(crate) fn add_tabs<T>(app: &mut App)
where
    T: Resource<Mutability = Mutable> + Default + Copy + PartialEq,
{
    app.init_resource::<T>().add_observer(choose::<T>);
}

pub(crate) fn spawn_tabs<T: Resource + Copy + PartialEq>(
    card: &mut ChildSpawnerCommands,
    current: T,
    tabs: &[(T, &str)],
) {
    let mut list = card.spawn(widget::tab_list());
    list.entry::<Node>().and_modify(|mut node| {
        node.margin = UiRect::vertical(px(8));
    });
    list.with_children(|list| {
        for &(tab, name) in tabs {
            list.spawn((TabOf(tab), widget::wide_tab(name)))
                .insert_if(Checked, || tab == current);
        }
    });
}

fn choose<T>(activated: On<Activate>, tabs: Query<&TabOf<T>>, mut current: ResMut<T>)
where
    T: Resource<Mutability = Mutable> + Copy + PartialEq,
{
    if let Ok(tab) = tabs.get(activated.entity) {
        current.set_if_neq(tab.0);
    }
}
