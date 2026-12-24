#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lilia_github_desktop::program::Desktop;
use lilia_github_desktop::{host, notifications, tray};
use nana_ui::{
    DiagnosticsConfig, HostedRunError, NanaApplication, RuntimeApplication, WindowDescriptor,
    register_application_icon, window_icon_from_png,
};

fn main() -> Result<(), HostedRunError> {
    let identity = nana_ui_platform::application_identity!(
        id: "dev.lilia.github",
        name: "Lilia GitHub",
        version: env!("CARGO_PKG_VERSION"),
        vendor: "Lilia",
    );
    tray::enable();
    notifications::enable();
    if let Ok(icon) = window_icon_from_png(include_bytes!("../../src-tauri/icons/128x128@2x.png")) {
        register_application_icon(icon);
    }
    let mut application =
        NanaApplication::builder(identity).diagnostics(DiagnosticsConfig::default());
    // 同一份数据只由一个进程读写;再次启动时唤回已在运行(可能藏在托盘里)的窗口。
    if let Some(directory) = host::data_directory() {
        application = application.single_instance_in(directory);
    }
    application.run::<RuntimeApplication<Desktop>>(
        WindowDescriptor::new("Lilia GitHub")
            .initial_size(1240.0, 820.0)
            .minimum_size(960.0, 600.0)
            .persist_key("main"),
    )
}
