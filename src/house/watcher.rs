use super::{HouseFile, UnreadChange, load};
use bevy::{
    prelude::*,
    winit::{EventLoopProxyWrapper, WinitUserEvent},
};
use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, SystemTime},
};

const FILE_CHECK_INTERVAL: Duration = Duration::from_millis(100);

pub fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        watch_file
            .run_if(resource_changed::<HouseFile>)
            // why: the visual check runs without a window, so there is no event loop to wake up
            .run_if(resource_exists::<EventLoopProxyWrapper>)
            .before(load),
    );
}

fn watch_file(
    file: Res<HouseFile>,
    mut change: ResMut<UnreadChange>,
    event_loop: Res<EventLoopProxyWrapper>,
) -> Result {
    let path = file.0.clone();
    // why: the watcher of the previous house stops once nobody reads its changes
    *change = UnreadChange::default();
    let change = Arc::downgrade(&change.0);
    let event_loop = event_loop.clone();
    let mut seen = modified_at(&path);
    thread::Builder::new()
        .name("house file watcher".into())
        .spawn(move || {
            loop {
                thread::sleep(FILE_CHECK_INTERVAL);
                let Some(change) = change.upgrade() else {
                    break;
                };
                let current = modified_at(&path);
                // why: some editors remove the file for a moment while saving
                if current.is_none() || current == seen {
                    continue;
                }
                seen = current;
                change.store(true, Ordering::Release);
                // why: the app sleeps until input arrives, so it would not notice the change
                if event_loop.send_event(WinitUserEvent::WakeUp).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}

fn modified_at(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}
