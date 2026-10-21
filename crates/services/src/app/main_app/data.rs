use anyhow::Result;

use super::MainApp;

impl MainApp {
    pub fn refresh_all_data(&self) -> Result<()> {
        self.notify_data_changed();
        Ok(())
    }

    pub fn check_local_files(&self) -> Result<(usize, Vec<String>)> {
        self.attachment_service.check_local_files(&self.db)
    }

    /// 开发维护入口；UI 完成二次确认后调用。
    pub fn clear_local_database(&self) -> Result<()> {
        self.sync_service.clear_local_database()
    }

    pub fn clear_local_files(&self) -> Result<()> {
        self.sync_service.clear_local_files()
    }
}
