use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowState {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub is_maximized: bool,
    #[serde(default)]
    pub is_fullscreen: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUiState {
    pub expanded_folder_ids: HashSet<String>,
    pub selected_sidebar_item: Option<String>,
    pub sort_field: Option<String>,
    pub sort_asc: bool,
    #[serde(default)]
    pub left_sidebar_width: Option<f64>,
    #[serde(default)]
    pub right_sidebar_width: Option<f64>,
    #[serde(default)]
    pub translation_keys: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub tags_sidebar_expanded: bool,
    #[serde(default = "default_true")]
    pub translation_original_expanded: bool,
    #[serde(default)]
    pub pdf_page_color_mode: Option<String>,
    #[serde(default)]
    pub webdav_password: String,
    #[serde(default)]
    pub google_drive_refresh_token: String,
    pub window_state: WindowState,
}

impl Default for AppUiState {
    fn default() -> Self {
        Self {
            expanded_folder_ids: HashSet::new(),
            selected_sidebar_item: None,
            sort_field: None,
            sort_asc: false,
            left_sidebar_width: None,
            right_sidebar_width: None,
            translation_keys: HashMap::new(),
            tags_sidebar_expanded: true,
            translation_original_expanded: true,
            pdf_page_color_mode: None,
            webdav_password: String::new(),
            google_drive_refresh_token: String::new(),
            window_state: WindowState::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfState {
    pub id: String,
    pub path: String,
    pub page_index: u16,
    pub zoom_level: f32,
    pub offset_y: f32,
    pub fit_to_width: bool,
    pub auto_translate: bool,
    pub is_left_sidebar_open: bool,
    pub is_right_sidebar_open: bool,
    pub left_sidebar_width: f32,
    pub right_sidebar_width: f32,
    pub last_read_at: u64,
}

/// Per-file reading progress used by the current PDF tab viewer.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PdfReadingState {
    pub page_index: u16,
    #[serde(default)]
    pub fit_to_width: bool,
    #[serde(default)]
    pub offset_in_rems: bool,
    pub zoom_level: f32,
    #[serde(default)]
    pub offset_x: f32,
    pub offset_y: f32,
    pub last_read_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PdfTabEntry {
    pub literature_id: String,
    pub attachment_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PdfTabSession {
    pub tabs: Vec<PdfTabEntry>,
    pub active_tab_id: Option<String>,
}
