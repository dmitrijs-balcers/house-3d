use bevy::{
    log::{
        BoxedLayer, Level, LogPlugin,
        tracing::{
            Event, Subscriber,
            field::{Field, Visit},
        },
        tracing_subscriber::{Layer, layer::Context},
    },
    prelude::*,
};
use std::{
    fmt::{Debug, Write},
    mem,
    sync::{Mutex, PoisonError},
};

static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct ErrorCollector;

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" && write!(self.0, "{value:?}").is_err() {
            self.0.push_str("unreadable error");
        }
    }
}

impl<S: Subscriber> Layer<S> for ErrorCollector {
    fn on_event(&self, event: &Event, _: Context<S>) {
        if *event.metadata().level() == Level::ERROR {
            let mut message = Message(String::new());
            event.record(&mut message);
            ERRORS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.0);
        }
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "LogPlugin asks for this signature"
)]
fn collector(_: &mut App) -> Option<BoxedLayer> {
    Some(Box::new(ErrorCollector))
}

// why: the log of a process can be set up only once, while every scene has its own app
pub(super) fn collect_errors() {
    App::new().add_plugins(LogPlugin {
        level: Level::ERROR,
        custom_layer: collector,
        ..default()
    });
}

pub(super) fn take_errors() -> Vec<String> {
    mem::take(&mut *ERRORS.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(super) fn has_errors() -> bool {
    !ERRORS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
}
