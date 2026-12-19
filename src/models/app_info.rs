pub struct AppInfo;

impl AppInfo {
    pub const APP_NAME: &'static str = "SyncRimLite";
    pub const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    pub fn display_version() -> String {
        format!("v{}", Self::VERSION)
    }

    pub fn name_with_version() -> String {
        format!("{} v{}", Self::APP_NAME, Self::VERSION)
    }
}
