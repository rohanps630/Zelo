//! Shared support for the element-message integration suites (B03): the
//! frame step, label lookup and click/key helpers they used to repeat.
//! Included with `#[allow(dead_code)]`: each suite uses a subset.

use zelo::app::{App, AppEvent, Runtime};
use zelo::prelude::*;

/// One frame with the runtime's own viewport and scale at a fixed step.
pub fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
    rt.mark_frame_presented();
}

/// A key press (no modifiers) followed by a settled frame.
pub fn key(rt: &mut Runtime<impl App>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

/// Center of the first visible node carrying `label`, in logical pixels.
pub fn center<A: App>(rt: &Runtime<A>, label: &str) -> Point {
    rt.arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default()
}

/// A full pointer click on the center of `label`: move, press, release,
/// then a settled frame.
pub fn click<A: App>(rt: &mut Runtime<A>, label: &str) {
    let position = center(rt, label);
    let _ = rt.handle_app_event(AppEvent::PointerMoved(position));
    frame(rt);
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position,
    });
    frame(rt);
}
