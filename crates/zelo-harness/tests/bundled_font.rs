//! Deterministic-font probe: headless text must render with the bundled
//! Inter font, pixel-identical on every machine. If the registration in
//! `HeadlessSession::new` (or the `bundled-font` feature wiring) is removed,
//! this hash changes on any host whose system sans differs from Inter —
//! which is the point: the test must fail, not adapt.

use zelo_core::{Color, Point, Size};
use zelo_harness::HeadlessSession;
use zelo_paint::TextRunSpec;

fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        hash ^= u64::from(*byte);
    }
    hash
}

const BUNDLED_TEXT_HASH: u64 = 9_194_845_126_636_163_644;

#[test]
fn headless_text_renders_with_the_bundled_font() {
    let mut session = HeadlessSession::new(Size::new(400.0, 120.0), 1.0);
    session.render_frame(Color::WHITE, |list| {
        list.push_text_run(
            TextRunSpec::new(
                Point::new(10.0, 10.0),
                "Hamburgefonstiv",
                40.0,
                Color::BLACK,
            )
            .frame(Size::new(380.0, 60.0)),
        );
    });
    let surface = session.renderer().surface();
    assert_eq!(
        checksum(surface.pixels()),
        BUNDLED_TEXT_HASH,
        "bundled-font probe hash (actual shown left)"
    );
}
