#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lilia_github_desktop::program::Desktop;
use nana_ui::{
    ApplicationIdentity, DiagnosticsConfig, HostedRunError, NanaApplication, RuntimeApplication,
    WindowDescriptor,
};

fn main() -> Result<(), HostedRunError> {
    let identity = ApplicationIdentity::new(
        "dev.lilia.github",
        "Lilia GitHub",
        env!("CARGO_PKG_VERSION"),
    );
    NanaApplication::builder(identity)
        .diagnostics(DiagnosticsConfig::default())
        .run::<RuntimeApplication<Desktop>>(
            WindowDescriptor::new("Lilia GitHub")
                .initial_size(1240.0, 820.0)
                .minimum_size(960.0, 600.0)
                .persist_key("main"),
        )
}
