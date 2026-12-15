//! `WindowOptions` builders (D6): `new` keeps the defaults, `size` and
//! `min_size` set exactly their own field.

use zelo_platform::WindowOptions;

#[test]
fn new_sets_the_title_and_keeps_every_other_default() {
    let defaults = WindowOptions::default();
    let options = WindowOptions::new("Notes");
    assert_eq!(options.title, "Notes");
    assert_eq!(options.size, defaults.size);
    assert_eq!(options.min_size, defaults.min_size);
    assert_eq!(options.app_name, defaults.app_name);
    assert!(options.menu_bar.is_none());
}

#[test]
fn size_sets_only_the_initial_size() {
    let options = WindowOptions::new("Notes").size(1280.0, 720.0);
    assert_eq!(options.size.width, 1280.0);
    assert_eq!(options.size.height, 720.0);
    assert_eq!(options.title, "Notes");
    assert_eq!(options.min_size, WindowOptions::default().min_size);
}

#[test]
fn min_size_wraps_the_pair_in_some() {
    let options = WindowOptions::default().min_size(320.0, 240.0);
    let min = options.min_size;
    assert!(min.is_some());
    assert_eq!(min.map(|size| size.width), Some(320.0));
    assert_eq!(min.map(|size| size.height), Some(240.0));
    // The initial size stays the default; min_size does not resize the window.
    assert_eq!(options.size, WindowOptions::default().size);
}

#[test]
fn builders_chain_and_keep_the_last_call() {
    let options = WindowOptions::new("Zelo")
        .size(900.0, 700.0)
        .min_size(480.0, 360.0)
        .size(1024.0, 768.0);
    assert_eq!(options.size.width, 1024.0);
    assert_eq!(options.size.height, 768.0);
    assert_eq!(options.min_size.map(|size| size.width), Some(480.0));
}
