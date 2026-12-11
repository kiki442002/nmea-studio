pub mod app;
pub mod branding;
pub mod file_dialog;
pub mod gauges;
pub mod plotter;
pub mod port_selector;
pub mod tabs;
pub mod theme;
pub mod traffic_monitor;

pub use app::{NmeaStudioApp, WorkspaceTab};
pub use branding::{
    AppBranding, draw_app_logo_badge, encode_app_logo_ico, encode_rgba_to_png,
    generate_app_logo_rgba,
};
pub use file_dialog::{
    DirEntryItem, FileDialogAction, FileDialogMode, ProjectFileDialog, pick_native_file_dialog,
};
pub use port_selector::DevicePortSelector;
pub use tabs::custom_builder::{CustomBuilderState, parse_hex_bytes};
pub use theme::{StudioTheme, ThemePalette, apply_ui_density, configure_studio_theme};
pub use traffic_monitor::{TrafficMonitor, matches_traffic_filter};
