//! The Zelo component catalog: a filterable sidebar, one interactive page for
//! every widget Zelo ships, and a live theme toggle, rendered by the CPU pipeline.
//!
//! Run it with:
//!
//! ```bash
//! cargo run --release -p zelo --example catalog --features catalog
//! ```

use std::process::ExitCode;

use zelo::app::run;
use zelo::catalog::Catalog;
use zelo::platform::WindowOptions;
use zelo::prelude::Size;

fn main() -> ExitCode {
    let options = WindowOptions {
        app_name: Some("Zelo Catalog".to_owned()),
        min_size: Some(Size::new(480.0, 360.0)),
        menu_bar: None,
        title: "Zelo Catalog".to_owned(),
        size: Size::new(1100.0, 740.0),
        ..WindowOptions::default()
    };
    match run(options, Catalog::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo catalog error: {error}");
            ExitCode::FAILURE
        }
    }
}
