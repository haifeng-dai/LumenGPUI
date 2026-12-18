//! Stable system record IDs shared by storage, services and UI.

// UUIDv5 namespace d3a4fc8c-a6dc-50aa-b8e1-2ead0c96a335 (urn:lumen:system-records).
pub const FOLDER_ALL: &str = "d24c1e68-799b-5b63-9b9d-74013e50b337";
pub const FOLDER_UNCATEGORIZED: &str = "56eb44fc-25f8-5b3b-84c8-09ad7bae055b";
pub const FOLDER_TRASH: &str = "51418727-2345-554e-8247-db3f732e8093";
pub const FEED_ALL: &str = "fd4718b8-62be-5bb6-87ad-86a78c535790";
pub const FEED_UNREAD: &str = "a739b5f8-cd06-5089-b49c-27b0d19f1217";
pub const FEED_READ: &str = "e8a2a37e-7114-5c22-97ba-7f9476848c3c";
pub const SYSTEM_FOLDERS: &[&str] = &[FOLDER_ALL, FOLDER_UNCATEGORIZED, FOLDER_TRASH];
