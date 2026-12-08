//! Polished interactive gallery: every v0.1 widget, a live theme toggle, and a
//! 100,000-row virtual list tab, all rendered by the CPU pipeline.

use std::process::ExitCode;

use zelo::app::run;
use zelo::gallery::Gallery;
use zelo::platform::WindowOptions;
use zelo::prelude::Size;

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "Zelo — Gallery".to_owned(),
        size: Size::new(900.0, 680.0),
    };
    match run(options, Gallery::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("zelo gallery error: {err}");
            ExitCode::FAILURE
        }
    }
}
