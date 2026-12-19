use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::TypeBooklet => "Booklet",
        I18nKey::TypeInBook => "Book Section",
        I18nKey::TypeInCollection => "Book Chapter",
        I18nKey::TypeManual => "Manual",
        I18nKey::TypeMastersThesis => "Master's Thesis",
        I18nKey::TypePhdThesis => "Doctoral Thesis",
        I18nKey::TypeProceedings => "Conference Proceedings",
        I18nKey::TypeUnpublished => "Unpublished Work",
        I18nKey::PublicationJournalName => "Journal Name",
        I18nKey::PublicationConferenceName => "Conference Name",
        I18nKey::PublicationBookName => "Book Title",
        I18nKey::PublicationGenericName => "Publication Name",
        I18nKey::PublicationConferenceAbbreviation => "Conference Abbreviation",
        I18nKey::PublicationGenericAbbreviation => "Publication Abbreviation",
        I18nKey::ReviewConference => "Conference",
        I18nKey::ReviewCustomFolder => "Custom folder",
        I18nKey::ReviewCCFRank => "CCF rank",
        I18nKey::ReviewJCRRank => "JCR quartile",
        I18nKey::ReviewCASRank => "CAS division",

        I18nKey::ReviewApply => "Apply selection",
        I18nKey::ReviewSelectSource => "Choose the source to use",
        I18nKey::ReviewWholeRecord => {
            "This choice applies to the entire record, including its deletion state. Other related records are handled separately."
        }
        I18nKey::ReviewWholeFile => {
            "This choice applies only to this attachment. Database conflicts are handled separately."
        }
        I18nKey::ReviewInvalidRecord => {
            "The record could not be parsed and has been retained. Reload or check the log."
        }
        I18nKey::ReviewUnavailable => "Not available for display yet",
        I18nKey::ReviewAnnotations => "Annotations",
        I18nKey::ReviewRecordedFileSize => "Size in local record",
        I18nKey::ReviewRecordedHash => "Local hash at conflict detection",
        I18nKey::ReviewSyncItems => "Pending items: {}",
        I18nKey::ReviewFilePreviewNote => {
            "PDF previews are not available yet. Unknown remote names and sizes do not mean the file is missing."
        }
        I18nKey::ReviewReferencesReadFailed => {
            "Local reference information could not be read. Previous content is retained. Please reload."
        }

        I18nKey::ReviewMergeBusy => {
            "A literature merge is already running in the background. Wait for it to finish, then reload."
        }
        I18nKey::ReviewDuplicate => "Duplicate merge",
        I18nKey::ReviewA => "Literature A",
        I18nKey::ReviewB => "Literature B",
        I18nKey::ReviewMaster => "Primary record",
        I18nKey::ReviewUseAsMaster => "Use as primary",
        I18nKey::ReviewMerge => "Merge selected records",
        I18nKey::ReviewMergePartial => {
            "Some operations may have completed. There is no automatic rollback or retry. Close this view, inspect the library, then scan for duplicates again."
        }
        I18nKey::ReviewMergeChanged => {
            "The current records or attachment choices could not be verified. Reload and review before trying again. The merge has not started."
        }
        I18nKey::ReviewReload => "Reload",
        I18nKey::ReviewMergeFailure => "Merge incomplete. Failed stage:",
        I18nKey::ReviewRelations => "Move related data",
        I18nKey::ReviewNoFieldDifferences => {
            "Metadata matches; related content still needs confirmation"
        }
        I18nKey::ReviewComplexPlaceholder => {
            "Note and annotation previews are not available yet. Existing migration rules apply when merging."
        }
        I18nKey::ReviewMembers => "{} records remaining in this group",
        I18nKey::ReviewProcessing => "Processing",

        I18nKey::ReviewSkip => "Skip item",
        I18nKey::ReviewFailed => "Failed",

        I18nKey::ReviewTitle => "Literature review",
        I18nKey::ReviewBack => "Back to list",
        I18nKey::ReviewDifferences => "Different fields",
        I18nKey::ReviewFetched => "Fetched data",
        I18nKey::ReviewUntitled => "Untitled",
        I18nKey::ReviewEmpty => "None",
        I18nKey::ReviewBibtexEditor => "Editors",
        I18nKey::ReviewBibtexSource => "BibTeX source",
        I18nKey::ReviewOriginalBooktitle => "Original proceedings title",
        I18nKey::ReviewOrganization => "Organization",
        I18nKey::BibtexChapter => "Chapter",
        I18nKey::BibtexSchool => "School",
        I18nKey::BibtexInstitution => "Institution",
        I18nKey::BibtexNote => "BibTeX note",
        I18nKey::BibtexMissingFields => "Missing required fields",
        I18nKey::ReviewOnlyDifferences => "Differences only",
        I18nKey::ReviewMetadata => "Metadata comparison",
        I18nKey::ReviewPending => "Pending",
        I18nKey::ReviewSaveFailed => {
            "Could not save. Your choices are retained. Check the log before retrying."
        }

        I18nKey::SyncDocumentOpen => "PDF is open. Update deferred; close the document and retry.",
        I18nKey::SyncLegacyRecovery => {
            "The server for this legacy recovery record is unknown. Files are retained for inspection; overwriting the current server is disabled."
        }
        I18nKey::SyncFileMissing => "Attachment file missing locally and remotely",
        I18nKey::SyncFileInvalidMetadata => {
            "Invalid attachment metadata or missing parent literature"
        }
        I18nKey::SyncFileUnavailable => {
            "Cannot access the local attachment path; check permissions and file type"
        }
        I18nKey::SyncLiteratureLabel => "Literature",
        I18nKey::SyncAttachmentLabel => "Attachment",
        I18nKey::SyncLocalPathLabel => "Local path",
        I18nKey::SyncRemoteTargetLabel => "Remote target",
        I18nKey::SyncObjectPathLabel => "Object path",
        I18nKey::SyncRunLabel => "Sync run",
        I18nKey::SyncRecoveryRequired => {
            "File update is incomplete. Original and downloaded files are retained; inspect the recovery folder."
        }
        I18nKey::SyncRetainedFiles => "Show retained files",
        I18nKey::SyncPdfUpdateWarning => {
            "The remote PDF may have a different layout; annotations are not migrated automatically. Open documents will close and reopen after a successful update."
        }

        I18nKey::SyncRecheckRequired => "Attachment sync needs to be checked again",
        I18nKey::SyncCancelled => "Waiting cancelled",

        I18nKey::SyncReplaceLocalWithRemote => "Replace local with remote",
        I18nKey::SyncReplaceRemoteWithLocal => "Replace remote with local",
        I18nKey::SyncConfirmReplacement => "Confirm synchronization replacement",
        I18nKey::SyncReplacementSavedTarget => {
            "Uses the saved sync target. Enable and save the corresponding settings before replacing data."
        }
        I18nKey::SyncSaveBeforeReplacement => {
            "Save and enable the corresponding sync settings, then wait for them to apply."
        }
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV syncs attachment files only. On a new device, connect the metadata database or import a library backup before syncing attachments."
        }
        I18nKey::SyncQueued => "Waiting for the preceding sync operation",
        I18nKey::SyncCancelWaiting => "Cancel waiting",
        I18nKey::SyncChooseDirection => "Choose direction",

        I18nKey::WebDavSwitchTitle => "Switch WebDAV storage",
        I18nKey::WebDavSwitchDescription => {
            "Use local: upload all available local attachments, overwriting matching remote objects. Other remote files are kept. Use remote: move all local managed attachment files to the system trash, then switch. Downloads follow the normal sync settings: on demand when opened, or automatically when on-demand downloading is off. Cancel keeps the current configuration."
        }
        I18nKey::WebDavSwitchUseLocal => "Use local (overwrite remote)",
        I18nKey::WebDavSwitchUseRemote => "Use remote (trash local files)",
        I18nKey::SyncTargetSwitchInProgress => "Switching sync targets…",

        I18nKey::Library => "Library",
        I18nKey::Subscription => "Subscription",
        I18nKey::AllLiterature => "All Literatures",
        I18nKey::Uncategorized => "Uncategorized",
        I18nKey::Trash => "Trash",
        I18nKey::Tags => "Tags",
        I18nKey::AllSubscription => "All Subscriptions",
        I18nKey::Unread => "Unread",
        I18nKey::StatusReading => "Reading",
        I18nKey::StatusRead => "Read",
        I18nKey::FolderNamePlaceholder => "Folder Name",
        I18nKey::TagNamePlaceholder => "Tag Name",
        I18nKey::SearchOrCreateTags => "Search or create tags...",
        I18nKey::CreateTag => "Create tag",
        I18nKey::Version => "Version",
        I18nKey::EmptyFolder => "Folder is empty",
        I18nKey::NoMatchFound => "No matching literatures found",
        I18nKey::SearchBoxPlaceholder => "Search literatures, authors or journals...",
        I18nKey::ManualAdd => "Manual Add",
        I18nKey::BibTeXImport => "BibTeX Import",
        I18nKey::DoiImport => "DOI Import",
        I18nKey::ArXivImport => "arXiv Import",
        I18nKey::DblpSearch => "DBLP Search",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "Find Duplicates",
        I18nKey::NewFolder => "New Folder",
        I18nKey::ExpandAllFolders => "Expand All",
        I18nKey::CollapseAllFolders => "Collapse All",
        I18nKey::EmptyTrash => "Empty Trash",
        I18nKey::Rename => "Rename",
        I18nKey::Delete => "Delete",
        I18nKey::NewSubscription => "New Subscription",
        I18nKey::OpenInBrowser => "Open in Browser",
        I18nKey::MarkAsRead => "Mark as Read",
        I18nKey::MarkAsUnread => "Mark as Unread",
        I18nKey::UpdateSubscription => "Update",
        I18nKey::EditSubscription => "Modify",
        I18nKey::Unsubscribe => "Delete",
        I18nKey::AddSubscription => "Add Subscription",
        I18nKey::UpdateAllSubscriptions => "Update All Subscriptions",
        I18nKey::SubscriptionUpdated => "Subscription {} updated",
        I18nKey::SubscriptionUpdateFailed => "Subscription {} update failed: {}",
        I18nKey::NewSubFolder => "New Sub-folder",
        I18nKey::Edit => "Edit",
        I18nKey::Quit => "Quit",
        I18nKey::PermanentDelete => "Permanent Delete",
        I18nKey::CopyCitation => "Citation",
        I18nKey::FetchFrom => "Fetch from...",
        I18nKey::BatchFetchMetadata => "Batch Update Metadata",
        I18nKey::AddTo => "Add to...",
        I18nKey::RestoreTo => "Restore to...",
        I18nKey::RemoveFromFolder => "Remove from Folder",
        I18nKey::RevealInFinder => "Reveal in Finder",
        I18nKey::RevealInExplorer => "Reveal in Explorer",
        I18nKey::OpenPath => "Open Path",
        I18nKey::ReplaceFile => "Replace File",
        I18nKey::DeleteFile => "Delete Permanently",
        I18nKey::Export => "Export",
        I18nKey::ExportAnnotatedPdf => "Export PDF with Annotations",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF exported (with annotations)",
        I18nKey::ExportAnnotatedPdfFailed => "Failed to export annotated PDF",
        I18nKey::ExportAnnotatedPdfNoAnnotations => "This document has no annotations to export",
        I18nKey::ExportLibrary => "Export Library",
        I18nKey::ExportLibrarySuccess => {
            "Exported: {} literatures, {} attachments ({} skipped), {} annotations"
        }
        I18nKey::ExportLibraryFailed => "Failed to export library: {}",
        I18nKey::ExportLibrarySelectFolder => "Select export parent folder",
        I18nKey::ImportLibrary => "Import Library",
        I18nKey::ImportLibrarySuccess => {
            "Import finished: {} literature id(s) reused, {} new after conflict; {} attachments ({} renamed on copy, {} by template); {} authors reused; {} tags reused. Run duplicate detection if needed."
        }
        I18nKey::ImportLibraryFailed => "Failed to import library: {}",
        I18nKey::ImportLibrarySelectPackage => "Select an export package or its parent folder",
        I18nKey::SelectNewFile => "Select New File",
        I18nKey::Confirm => "OK",
        I18nKey::LoadingMetadata => "Fetching metadata from remote source...",
        I18nKey::FetchFailed => "Fetch Failed",
        I18nKey::Retry => "Retry",
        I18nKey::Close => "Close",
        I18nKey::ConfirmFetch => "Fetch Now",
        I18nKey::FetchFromSource => "Fetch from {}",
        I18nKey::FetchPlaceholderDoi => "Please enter DOI (e.g. 10.1000/xyz123)",
        I18nKey::FetchPlaceholderArxiv => "Please enter arXiv ID (e.g. 2101.12345)",
        I18nKey::FetchPlaceholderBibtex => "Please paste BibTeX content",
        I18nKey::FetchPlaceholderDblp => "Enter title or keywords to search DBLP",
        I18nKey::FetchPlaceholderOpenAlex => "Enter title or keywords to search OpenAlex",
        I18nKey::NoContentOrInvalidFormat => "Content empty or invalid format",
        I18nKey::ImportFailed => "Import Failed",

        I18nKey::LiteratureEditor => "Literature Editor",
        I18nKey::AuthorPlaceholder => "Authors (comma separated)",
        I18nKey::JournalPlaceholder => "Journal / Conference / Book Title",
        I18nKey::Month => "Month",
        I18nKey::Day => "Day",
        I18nKey::Publisher => "Publisher",
        I18nKey::LocalData => "Local Data",
        I18nKey::RemoteData => "Remote Data",
        I18nKey::SubscriptionEditor => "Subscription Editor",
        I18nKey::FeedName => "Name",
        I18nKey::FeedUrl => "URL",
        I18nKey::UpdateInterval => "Update Interval",
        I18nKey::SubscriptionNamePlaceholder => "Name (e.g. arXiv cs.CV)",
        I18nKey::SubscriptionUrlPlaceholder => "RSS URL",
        I18nKey::UpdateIntervalPlaceholder => "Update interval (hours)",
        I18nKey::Add => "Add",

        I18nKey::SelectedSubscriptionCount => "{} subscription items selected",
        I18nKey::AddToLibrary => "+ Add to Library",
        I18nKey::UpdatedAt => "Updated At",
        I18nKey::NoSubscriptionSelected => "No subscription selected",
        I18nKey::NoAbstract => "No abstract available",

        I18nKey::CopyCitationTitle => "Citation",
        I18nKey::Style => "Style",
        I18nKey::Preview => "Preview",
        I18nKey::NoLiteratureSelectedForCitation => "No literature selected",
        I18nKey::CitationError => "Failed to generate citation",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "Copied to clipboard",
        I18nKey::CitationSettings => "Citation Settings",
        I18nKey::AbbreviateJournalInCitation => "Abbreviate journal name in citations",

        I18nKey::Type => "Type",
        I18nKey::TypeArticle => "Journal Article",
        I18nKey::TypeBook => "Book",
        I18nKey::TypeConference => "Conference Paper",
        I18nKey::TypeThesis => "Thesis",
        I18nKey::TypePreprint => "Preprint",
        I18nKey::TypeTechnicalReport => "Technical Report",
        I18nKey::TypeWebpage => "Webpage",
        I18nKey::TypeOther => "Other",
        // Literature Detail
        I18nKey::Folders => "Folders",
        I18nKey::Title => "Title",
        I18nKey::Authors => "Authors",
        I18nKey::Journal => "Journal",
        I18nKey::Year => "Year",
        I18nKey::Volume => "Vol.",
        I18nKey::Issue => "Issue",
        I18nKey::Pages => "Pages",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::Abstract => "Abstract",
        I18nKey::Notes => "Notes",
        I18nKey::Attachments => "Attachments",
        I18nKey::NoLiteratureSelected => "No Literature Selected",
        I18nKey::SelectedCount => "{} literatures selected",
        I18nKey::MainFile => "Main File",
        I18nKey::Attachment => "Attachment",
        I18nKey::SetAsMainFile => "Set as Main File",
        I18nKey::SetAsAttachment => "Set as Attachment",
        I18nKey::Expand => "Expand All ↓",
        I18nKey::Collapse => "Collapse ↑",
        I18nKey::Publication => "Publication",
        I18nKey::PublicationAbbreviation => "Journal Abbreviation",
        I18nKey::RelatedLiterature => "Related Literature",
        I18nKey::AddCitation => "Add Citation",
        I18nKey::References => "References",
        I18nKey::CitedBy => "Cited By",
        I18nKey::Settings => "Settings",
        I18nKey::Language => "Language",
        I18nKey::Appearance => "Appearance",
        I18nKey::UiScale => "UI Scale",
        I18nKey::LogLevel => "Log Level",
        I18nKey::NotificationLevel => "Notification Level",
        I18nKey::ThemeStyle => "Theme Style",
        I18nKey::Theme => "Theme",
        I18nKey::Dark => "Dark",
        I18nKey::Light => "Light",
        I18nKey::System => "System",
        I18nKey::General => "General",
        I18nKey::SyncReady => "Ready",
        I18nKey::SyncDisabled => "Disabled",
        I18nKey::SyncRunning => "Syncing…",
        I18nKey::SyncSetupRequired => "Sync target setup required",
        I18nKey::SyncDetails => "Details",
        I18nKey::SyncOperationFailed => "Sync operation failed. Retry or check the logs.",
        I18nKey::SyncTargetChanged => "Sync target or settings changed. Save and confirm again.",
        I18nKey::SyncLocalChanged => "Local data changed. Recheck and confirm again.",
        I18nKey::SyncRemoteChanged => {
            "Remote data changed or its version is uncertain. Recheck before continuing."
        }
        I18nKey::SyncUnsupported => {
            "This backend does not support this safe operation. No write was performed."
        }
        I18nKey::SyncLocalUnavailable => {
            "The local file or record is unavailable. Check it and retry."
        }
        I18nKey::SyncRemoteRecordMissing => {
            "Expected records are missing remotely. Local data was preserved. Check the target and reconfirm the setup direction if needed."
        }
        I18nKey::SyncRemoteMissing => {
            "The remote file is missing. Existing local data was preserved."
        }
        I18nKey::SyncConflictChanged => {
            "The record or conflict changed. Review the refreshed content and confirm again."
        }
        I18nKey::SyncConflictMissing => "This conflict no longer exists. Refresh the status.",
        I18nKey::SyncSetupInterrupted => {
            "The target switch was interrupted or replaced by new settings. Confirm again."
        }
        I18nKey::SyncSetupComplete => "Sync target switch completed",
        I18nKey::SyncTestDatabaseFirst => "Successfully test the current database settings first",
        I18nKey::SyncTestWebDavFirst => "Successfully test the current WebDAV settings first",
        I18nKey::SyncAuthorizeDriveFirst => "Authorize the current Google Drive settings first",
        I18nKey::SyncKeepLocal => "Keep local",
        I18nKey::SyncTakeRemote => "Use remote",
        I18nKey::SyncErrorBackend => {
            "The sync backend is disabled or its settings are unavailable."
        }
        I18nKey::SyncErrorList => "Could not list remote files. Check the connection and retry.",
        I18nKey::SyncErrorTransfer => {
            "File transfer did not complete. Check the connection or permissions and retry."
        }
        I18nKey::SyncStageDownload => "Download",
        I18nKey::SyncStageUpload => "Upload",
        I18nKey::SyncStageFiles => "Attachment processing",
        I18nKey::SyncStageSetup => "Connection setup",
        I18nKey::SyncErrorNetwork => "Network connection failed or timed out",
        I18nKey::SyncErrorAuthentication => "Authentication failed or access denied",
        I18nKey::SyncErrorPermission => "Write permission denied",
        I18nKey::SyncErrorDiskFull => "Disk space is insufficient",
        I18nKey::SyncErrorData => "Incompatible data format or database schema",
        I18nKey::SyncStateReadFailed => "Unable to read sync state. Check the logs and retry.",
        I18nKey::SyncNoHistory => "No sync history yet.",
        I18nKey::SyncErrorSummary => {
            "Could not save the sync result. Check local storage and retry."
        }
        I18nKey::SyncConfirmClearLocalDb => {
            "Danger: click again within 30 seconds to confirm clearing the local database"
        }
        I18nKey::SyncConfirmClearLocalFiles => {
            "Danger: click again within 30 seconds to confirm clearing local files"
        }
        I18nKey::SyncConfirmClearRemoteDb => {
            "Danger: click again within 30 seconds to confirm clearing the remote database"
        }
        I18nKey::SyncConfirmClearRemoteFiles => {
            "Danger: click again within 30 seconds to confirm clearing remote files"
        }
        I18nKey::SyncLocalDbCleared => "Local database cleared",
        I18nKey::SyncLocalFilesTrashed => "Local files moved to trash",
        I18nKey::SyncMaintenanceStarted => "Operation started; check the logs: {}",
        I18nKey::SyncLocalCheckComplete => "Local file check complete: {} checked, {} missing",
        I18nKey::SyncRemoteVersion => "Remote version",
        I18nKey::SyncLocalHash => "Local checksum",
        I18nKey::SyncFieldOther => "Other field",
        I18nKey::SyncFieldName => "Name",
        I18nKey::SyncFieldRead => "Read",
        I18nKey::SyncFieldAdded => "Added to library",
        I18nKey::SyncFieldDeleted => "Deleted",
        I18nKey::SyncFieldSize => "File size",
        I18nKey::SyncFieldOrder => "Order",
        I18nKey::SyncFieldDate => "Date",
        I18nKey::SyncFieldInterval => "Refresh interval",
        I18nKey::SyncFieldReference => "Related record",
        I18nKey::SyncFieldGeometry => "Position and range",
        I18nKey::SyncFieldColor => "Color",
        I18nKey::SyncFieldRating => "Rating",
        I18nKey::SyncYes => "Yes",
        I18nKey::SyncNo => "No",
        I18nKey::SyncReadingStatus => "Reading status",
        I18nKey::SyncToRead => "To read",
        I18nKey::Sync => "Sync",
        I18nKey::About => "About",
        I18nKey::Cancel => "Cancel",
        I18nKey::Save => "Save",
        I18nKey::LibrarySettings => "Library Settings",
        I18nKey::AttachmentDir => "Attachment Directory",
        I18nKey::AttachmentDirDesc => {
            "All PDF literatures and attachments will be saved in this directory"
        }
        I18nKey::DatabaseDir => "Database Directory",
        I18nKey::DatabaseDirDesc => "Where database files are stored",
        I18nKey::FilenameTemplate => "Filename Format",
        I18nKey::FilenameTemplateDesc => {
            "Custom renaming rules for attachments. Available variables: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}. Supports using '/' for folder hierarchy."
        }
        I18nKey::BatchRename => "Rename",
        I18nKey::BatchRenameCompleted => "Batch rename completed: {} succeeded, {} skipped",
        I18nKey::BatchRenameCompletedWithFailures => {
            "Batch rename completed: {} succeeded, {} skipped, {} failed. {}"
        }
        I18nKey::BatchRenameFailed => "Batch rename could not continue: {}",
        I18nKey::BatchRenameSourceNotRegularFile => {
            "Source file is missing or not a regular file: {}"
        }
        I18nKey::BatchRenameSourceNameUnreadable => "Source file name cannot be read",
        I18nKey::BatchRenameTargetExists => "Target file already exists: {}",
        I18nKey::BatchRenameRenameFailed => "File rename failed: {}",
        I18nKey::BatchRenameSaveFailed => {
            "Files were renamed but records were not saved; cannot continue: {}"
        }
        I18nKey::CleanupOrphanedFiles => "Cleanup",
        I18nKey::GeneralOptions => "General Options",
        I18nKey::AboutDesc => {
            "A high-performance literature management application built on GPUI. Focused on a clean, smooth, and powerful academic reading and research experience."
        }
        I18nKey::Copyright => "© 2026 Lumen. All rights reserved.",
        // Sort
        I18nKey::SortBy => "Sort",
        I18nKey::SortByTitle => "Title",
        I18nKey::SortByAuthor => "Author",
        I18nKey::SortByYear => "Year",
        I18nKey::SortByJournal => "Journal",
        I18nKey::SortByDateAdded => "Date Added",
        I18nKey::SortBySubscriptionSource => "Subscription Source",
        I18nKey::SortAscending => "Ascending",
        I18nKey::SortDescending => "Descending",

        // Sync
        I18nKey::FileSyncLastRun => "Last file sync",
        I18nKey::FileSyncSummaryUnavailable => "File sync summary unavailable",
        I18nKey::FileSyncNeedsAttention => {
            "File sync needs attention: conflicts, divergence, or unrecoverable objects"
        }
        I18nKey::FileSyncWaitingStatus => {
            "Attachments are waiting: an open document, pending records, or on-demand downloads"
        }
        I18nKey::SyncSkippedBusy => "A sync is already running; this request was not started",
        I18nKey::SyncUploaded => "Uploaded",
        I18nKey::SyncDownloaded => "Downloaded",
        I18nKey::SyncDeleted => "Deleted",
        I18nKey::SyncFailures => "Failed",
        I18nKey::SyncWaiting => "Waiting",
        I18nKey::SyncPendingDownload => "Pending download",
        I18nKey::SyncUnknownDivergence => "Divergence",
        I18nKey::SyncUnrecoverable => "Unrecoverable",
        I18nKey::DatabaseSyncNeedsSetup => "Choose database sync direction",
        I18nKey::DatabaseSyncSetupDescription => {
            "Use local replaces all Lumen data in the cloud. Use cloud replaces all local literature, notes, annotations and other library records. Records unique to the destination are deleted. Attachment files are kept; missing files follow your download settings. Stop sync on other devices before replacing the cloud, then reconnect them using the cloud copy. Cancel does not replace any data."
        }
        I18nKey::DatabaseSyncUseLocal => "Replace cloud with local",
        I18nKey::DatabaseSyncUseRemote => "Replace local with cloud",
        I18nKey::DatabaseSyncSetupComplete => {
            "Database replacement completed; incremental sync resumed"
        }
        I18nKey::DatabaseSyncConflict => "Database sync has conflicts",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "No displayable content differences were found, but sync versions conflict. Choose which copy to keep."
        }
        I18nKey::DatabaseSyncPartialFailure => "Database sync partially failed",
        I18nKey::DatabaseSyncPendingCount => "New changes pending",
        I18nKey::DatabaseSyncPendingLocalChanges => {
            "New local changes occurred during sync and are still pending"
        }
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "Remote data versions are below the local sync baseline (possible server rollback); local data was not overwritten — verify the server backup"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "Version regressions",
        I18nKey::DatabaseSyncError => "Database sync error",
        I18nKey::DatabaseSyncUploaded => "Uploaded",
        I18nKey::DatabaseSyncDownloaded => "Downloaded",
        I18nKey::DatabaseSyncConflictsCount => "Conflicts",
        I18nKey::DatabaseSyncFailuresCount => "Failures",
        I18nKey::TestConnection => "Test Connection",
        I18nKey::WebDavSettings => "WebDAV Settings",
        I18nKey::EnableWebDav => "Enable WebDAV",
        I18nKey::DatabaseSettings => "Database Settings",
        I18nKey::EndpointUrl => "Endpoint URL",
        I18nKey::Username => "Username",
        I18nKey::Password => "Password",
        I18nKey::RemotePath => "Remote Path",
        I18nKey::Host => "Host",
        I18nKey::Port => "Port",
        I18nKey::DatabaseName => "Database Name",
        I18nKey::EnableSSL => "Enable SSL",
        I18nKey::UseRemoteDatabase => "Use Remote Database",
        I18nKey::ConnectionSuccess => "Connection Success",
        I18nKey::ConnectionFailed => "Connection Failed",

        I18nKey::SyncMetadataTab => "Metadata Sync",
        I18nKey::EnableGoogleDrive => "Enable Google Drive",
        I18nKey::GoogleDriveDesc => "Sync attachments to Google Drive",
        I18nKey::ClientId => "Client ID",
        I18nKey::ClientSecret => "Client Secret",
        I18nKey::Authorize => "Authorize",
        I18nKey::DataManagement => "Data Management",
        I18nKey::ClearLocalDb => "Clear Local Database",
        I18nKey::ClearLocalFiles => "Clear Local Files",
        I18nKey::CheckLocalFiles => "Check Local Files",
        I18nKey::ClearCloudDb => "Clear Cloud Database",
        I18nKey::ClearCloudFiles => "Clear Cloud Files",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "PDF Viewer Settings",
        I18nKey::PdfViewerSettingsDesc => "Customize the application for opening PDF files",
        I18nKey::UseCustomPdfViewer => "Use Custom PDF Viewer",
        I18nKey::PdfViewerPathMacos => "macOS Application",
        I18nKey::PdfViewerPathWindows => "Windows Program",
        I18nKey::SelectMetadataCandidate => "Select the best matching metadata",

        // Network Proxy
        I18nKey::NetworkProxySettings => "Network Proxy",
        I18nKey::EnableProxyServer => "Enable Custom Proxy Server",
        I18nKey::ProxyAddress => "Proxy Server Address",
        I18nKey::ProxyDesc => "Supports HTTP, HTTPS or SOCKS5 protocol, e.g. http://127.0.0.1:7890",

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "File Not Found",
        I18nKey::FileNotFoundMsg => "Path {:?} does not exist",
        I18nKey::DataConsistentTitle => "Data Consistent",
        I18nKey::DataConsistentMsg => {
            "The fetched metadata is identical to the local data; no merge is required."
        }
        I18nKey::LiteratureMergedMsg => "\"{}\" was merged.",

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "This literature has no arXiv ID or related link; cannot fetch metadata from arXiv."
        }
        I18nKey::FetchFailedDblp => "The literature title is empty; cannot search on DBLP.",
        I18nKey::FetchFailedCrossref => {
            "This literature has no DOI field or it is empty; cannot fetch metadata from Crossref."
        }
        I18nKey::FetchFailedOpenAlex => "Both DOI and title are empty; cannot search on OpenAlex.",

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "Batch updating metadata ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "Translation Settings",
        I18nKey::TranslationSettingsDesc => {
            "Configure translation engine and API keys for the PDF reader."
        }
        I18nKey::TranslationEngine => "Translation Engine",
        I18nKey::TranslationSettingsTab => "Translation",
        I18nKey::NoApiKeyRequired => "This engine requires no API key and can be used directly.",
        I18nKey::AiBackend => "AI Backend",
        I18nKey::NiuTransApiKey => "NiuTrans API Key",
        I18nKey::GoogleApiKey => "Google Cloud API Key",
        I18nKey::BaiduApiKey => "Baidu AppID#Key",
        I18nKey::YoudaoApiKey => "Youdao AppID#Key",
        I18nKey::DeepLApiKey => "DeepL API Key",
        I18nKey::AiApiKey => "AI API Key",
        I18nKey::AiApiBase => "API Base URL",
        I18nKey::AiModel => "Model",
        I18nKey::AiTemperature => "Temperature",
        I18nKey::AiMaxTokens => "Max Tokens",
        I18nKey::AiContextWindow => "Context Window",
        I18nKey::AiCompressionStrategy => "Compression Strategy",
        I18nKey::SlidingWindow => "Sliding Window",
        I18nKey::SummaryCompression => "Summary",
        I18nKey::AiBackendName => "Name",
        I18nKey::AiBackendType => "Type",
        I18nKey::AiAddBackend => "Add Backend",
        I18nKey::AiActive => "Active",
        I18nKey::AiNoBackends => "No AI backends configured",
        I18nKey::TargetLanguage => "Target Language",
        I18nKey::EngineGoogleFree => "Google (Free)",
        I18nKey::EngineBingFree => "Bing (Free)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "NiuTrans",
        I18nKey::EngineBaidu => "Baidu",
        I18nKey::EngineYoudao => "Youdao",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "AI",
        I18nKey::AiBackendsSettingsTab => "AI Backends",
        I18nKey::AiChatSettingsTab => "AI Chat",
        I18nKey::DefaultSystemPrompt => "Default System Prompt",
        I18nKey::BackendSelection => "Backend Selection",
        I18nKey::ActiveBackend => "Active Backend",
        I18nKey::EnableThinking => "Thinking",
        I18nKey::InternalReaderDesc => {
            "When external reader is disabled, PDF will be opened with the built-in reader"
        }
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "Edit Notes (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "Unnamed Bookmark",
        I18nKey::SelectMacosPdfReader => "Select macOS PDF Reader",
        I18nKey::SelectWindowsPdfReader => "Select Windows PDF Reader",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "Enter note content...",
        I18nKey::ViewNote => "View Note",
        I18nKey::AddNote => "Add Note",
        I18nKey::Highlight => "Highlight",
        I18nKey::Underline => "Underline",
        I18nKey::LoadingOutline => "Loading outline...",
        I18nKey::NoOutline => "This document has no outline",
        I18nKey::RectangleAnnotation => "Rectangle",
        I18nKey::PageRange => "Page {}-{}",
        I18nKey::SinglePage => "Page {}",
        I18nKey::SelectTextToTranslate => "Select text to translate",
        I18nKey::Translate => "Translate",
        I18nKey::OriginalSection => "Original",
        I18nKey::TranslationSection => "Translation",
        I18nKey::Translating => "Translating...",
        I18nKey::TranslationPending => "Translation pending",
        I18nKey::NoNotes => "No notes yet",
        I18nKey::CopyAsImage => "Copy as Image",
        I18nKey::PdfEngineError => "PDF Render Engine Error",
        I18nKey::TranslationNotImplemented => "Translation not implemented",
        I18nKey::CreatePip => "New PiP",
        I18nKey::DeletePage => "Delete Page",
        I18nKey::SaveAsImage => "Save as Image",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "AI Chat",
        I18nKey::NewChat => "New Chat",
        I18nKey::ChatInputPlaceholder => "Type a message...",
        I18nKey::NoChatSessions => "No conversations yet",
        I18nKey::DeleteChat => "Delete Chat",
        I18nKey::SendSelection => "Send Selection",
        I18nKey::QuoteLabel => "Quote",
        I18nKey::AttachFile => "Attach File",
        I18nKey::NoAttachments => "No attachments",
        I18nKey::AiThinking => "Thinking...",
        I18nKey::BackToSessions => "Back to Sessions",
        I18nKey::EditSystemPrompt => "Edit System Prompt",
        I18nKey::DefaultChatTitle => "Chat",
        I18nKey::ChatSessionDeleted => "Chat session deleted",

        // PDF Search
        I18nKey::SearchInPdf => "Search PDF",
        I18nKey::SearchInputPlaceholder => "Enter search terms...",

        // Native macOS Menu
        I18nKey::Hide => "Hide Lumen",
        I18nKey::HideOthers => "Hide Others",
        I18nKey::ShowAll => "Show All",
        I18nKey::Services => "Services",

        I18nKey::AttachmentDownloading => "Downloading attachment file from remote...",
        I18nKey::AttachmentPendingDownloadNotice => {
            "Attachment has a pending on-demand sync status"
        }
        I18nKey::AttachmentUnrecoverableMissingNotice => {
            "Remote object does not exist; file cannot be recovered"
        }
        I18nKey::AttachmentFileConflictNotice => {
            "Both local and remote files have modified; automatic overwrite prevented"
        }
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "Missing trusted baseline or diverging contents; automatic overwrite prevented"
        }
        I18nKey::AttachmentRestoreFailedNotice => {
            "Failed to restore attachment; check connection and permissions"
        }
        I18nKey::AttachmentOpenFailedNotice => {
            "Failed to open attachment with the external program"
        }
    }
}
