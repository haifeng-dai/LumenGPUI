use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::TypeBooklet => "Broschüre",
        I18nKey::TypeInBook => "Buchteil",
        I18nKey::TypeInCollection => "Buchkapitel",
        I18nKey::TypeManual => "Handbuch",
        I18nKey::TypeMastersThesis => "Masterarbeit",
        I18nKey::TypePhdThesis => "Dissertation",
        I18nKey::TypeProceedings => "Konferenzband",
        I18nKey::TypeUnpublished => "Unveröffentlichtes Werk",
        I18nKey::PublicationJournalName => "Zeitschriftenname",
        I18nKey::PublicationConferenceName => "Konferenzname",
        I18nKey::PublicationBookName => "Buchtitel",
        I18nKey::PublicationGenericName => "Publikationsname",
        I18nKey::PublicationConferenceAbbreviation => "Konferenzkürzel",
        I18nKey::PublicationGenericAbbreviation => "Publikationskürzel",
        I18nKey::ReviewConference => "Konferenz",
        I18nKey::ReviewCustomFolder => "Benutzerordner",
        I18nKey::ReviewCCFRank => "CCF-Einstufung",
        I18nKey::ReviewJCRRank => "JCR-Quartil",
        I18nKey::ReviewCASRank => "CAS-Kategorie",

        I18nKey::ReviewApply => "Auswahl anwenden",
        I18nKey::ReviewSelectSource => "Wählen Sie die gewünschte Quelle",
        I18nKey::ReviewWholeRecord => {
            "Die Auswahl gilt für den gesamten Eintrag einschließlich seines Löschstatus. Andere verknüpfte Einträge werden getrennt behandelt."
        }
        I18nKey::ReviewWholeFile => {
            "Die Auswahl gilt nur für diesen Anhang. Datenbankkonflikte werden getrennt behandelt."
        }
        I18nKey::ReviewInvalidRecord => {
            "Der Eintrag konnte nicht gelesen werden und bleibt erhalten. Laden Sie neu oder prüfen Sie das Protokoll."
        }
        I18nKey::ReviewUnavailable => "Anzeige noch nicht verfügbar",
        I18nKey::ReviewAnnotations => "Anmerkungen",
        I18nKey::ReviewRecordedFileSize => "Größe im lokalen Eintrag",
        I18nKey::ReviewRecordedHash => "Lokaler Hash bei Konflikterkennung",
        I18nKey::ReviewSyncItems => "Ausstehende Vorgänge: {}",
        I18nKey::ReviewFilePreviewNote => {
            "PDF-Vorschauen sind noch nicht verfügbar. Unbekannte entfernte Namen und Größen bedeuten nicht, dass die Datei fehlt."
        }
        I18nKey::ReviewReferencesReadFailed => {
            "Lokale Verweise konnten nicht gelesen werden. Der vorherige Inhalt bleibt erhalten. Bitte neu laden."
        }

        I18nKey::ReviewMergeBusy => {
            "Eine Zusammenführung läuft bereits im Hintergrund. Warten Sie auf den Abschluss und laden Sie dann neu."
        }
        I18nKey::ReviewDuplicate => "Duplikate zusammenführen",
        I18nKey::ReviewA => "Publikation A",
        I18nKey::ReviewB => "Publikation B",
        I18nKey::ReviewMaster => "Haupteintrag",
        I18nKey::ReviewUseAsMaster => "Als Haupteintrag verwenden",
        I18nKey::ReviewMerge => "Einträge zusammenführen",
        I18nKey::ReviewMergePartial => {
            "Einige Vorgänge können bereits abgeschlossen sein. Es gibt kein automatisches Zurücksetzen oder Wiederholen. Schließen Sie die Ansicht, prüfen Sie die Bibliothek und suchen Sie erneut nach Duplikaten."
        }
        I18nKey::ReviewMergeChanged => {
            "Die Einträge oder die Anhangsauswahl konnten nicht geprüft werden. Laden und prüfen Sie die Daten erneut. Die Zusammenführung wurde nicht gestartet."
        }
        I18nKey::ReviewReload => "Neu laden",
        I18nKey::ReviewMergeFailure => "Zusammenführung unvollständig. Fehlgeschlagener Schritt:",
        I18nKey::ReviewRelations => "Verknüpfte Daten übertragen",
        I18nKey::ReviewNoFieldDifferences => {
            "Metadaten stimmen überein; verknüpfte Inhalte müssen bestätigt werden"
        }
        I18nKey::ReviewComplexPlaceholder => {
            "Die Vorschau von Notizen und Anmerkungen ist noch nicht verfügbar. Es gelten die bisherigen Übertragungsregeln."
        }
        I18nKey::ReviewMembers => "{} Einträge in dieser Gruppe verbleibend",
        I18nKey::ReviewProcessing => "Wird verarbeitet",

        I18nKey::ReviewSkip => "Eintrag überspringen",
        I18nKey::ReviewFailed => "Fehlgeschlagen",

        I18nKey::ReviewTitle => "Literaturvergleich",
        I18nKey::ReviewBack => "Zurück zur Liste",
        I18nKey::ReviewDifferences => "Abweichende Felder",
        I18nKey::ReviewFetched => "Abgerufene Daten",
        I18nKey::ReviewUntitled => "Ohne Titel",
        I18nKey::ReviewEmpty => "Keine",
        I18nKey::ReviewBibtexEditor => "Herausgeber",
        I18nKey::ReviewBibtexSource => "BibTeX-Quelle",
        I18nKey::ReviewOriginalBooktitle => "Originaltitel des Tagungsbands",
        I18nKey::ReviewOrganization => "Organisation",
        I18nKey::BibtexChapter => "Kapitel",
        I18nKey::BibtexSchool => "Hochschule",
        I18nKey::BibtexInstitution => "Institution",
        I18nKey::BibtexNote => "BibTeX-Anmerkung",
        I18nKey::BibtexMissingFields => "Fehlende Pflichtfelder",
        I18nKey::ReviewOnlyDifferences => "Nur Unterschiede",
        I18nKey::ReviewMetadata => "Metadatenvergleich",
        I18nKey::ReviewPending => "Ausstehend",
        I18nKey::ReviewSaveFailed => {
            "Speichern fehlgeschlagen. Ihre Auswahl bleibt erhalten. Prüfen Sie das Protokoll vor einem erneuten Versuch."
        }

        I18nKey::SyncDocumentOpen => {
            "PDF ist geöffnet. Aktualisierung zurückgestellt; Dokument schließen und erneut versuchen."
        }
        I18nKey::SyncLegacyRecovery => {
            "Der Server dieses alten Wiederherstellungseintrags ist unbekannt. Die Dateien bleiben zur Prüfung erhalten; das Überschreiben des aktuellen Servers ist deaktiviert."
        }
        I18nKey::SyncFileMissing => "Anhangdatei fehlt lokal und auf dem Server",
        I18nKey::SyncFileInvalidMetadata => {
            "Ungültige Anhangmetadaten oder fehlender Literaturdatensatz"
        }
        I18nKey::SyncFileUnavailable => {
            "Lokaler Anhangpfad nicht zugänglich; Berechtigungen und Dateityp prüfen"
        }
        I18nKey::SyncLiteratureLabel => "Literatur",
        I18nKey::SyncAttachmentLabel => "Anhang",
        I18nKey::SyncLocalPathLabel => "Lokaler Pfad",
        I18nKey::SyncRemoteTargetLabel => "Remote-Ziel",
        I18nKey::SyncObjectPathLabel => "Objektpfad",
        I18nKey::SyncRunLabel => "Synchronisationslauf",
        I18nKey::SyncRecoveryRequired => {
            "Dateiaktualisierung unvollständig. Original und Download bleiben erhalten; Wiederherstellungsordner prüfen."
        }
        I18nKey::SyncRetainedFiles => "Aufbewahrte Dateien anzeigen",
        I18nKey::SyncPdfUpdateWarning => {
            "Das Cloud-PDF kann ein anderes Layout haben; Anmerkungen werden nicht automatisch übertragen. Geöffnete Dokumente werden geschlossen und nach erfolgreicher Aktualisierung erneut geöffnet."
        }

        I18nKey::SyncRecheckRequired => "Dateisynchronisierung erneut prüfen",
        I18nKey::SyncCancelled => "Warten abgebrochen",

        I18nKey::SyncReplaceLocalWithRemote => "Lokal durch Remote ersetzen",
        I18nKey::SyncReplaceRemoteWithLocal => "Remote durch Lokal ersetzen",
        I18nKey::SyncConfirmReplacement => "Synchronisationsersetzung bestätigen",
        I18nKey::SyncReplacementSavedTarget => {
            "Verwendet das gespeicherte Synchronisationsziel. Aktivieren und speichern Sie zuerst die zugehörigen Einstellungen."
        }
        I18nKey::SyncSaveBeforeReplacement => {
            "Speichern und aktivieren Sie die zugehörigen Einstellungen und warten Sie auf deren Anwendung."
        }
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV synchronisiert nur Anhänge. Verbinden Sie auf einem neuen Gerät zuerst die Metadatenbank oder importieren Sie eine Bibliothekssicherung."
        }
        I18nKey::SyncQueued => "Warten auf den vorherigen Synchronisierungsvorgang",
        I18nKey::SyncCancelWaiting => "Warten abbrechen",
        I18nKey::SyncChooseDirection => "Richtung wählen",

        I18nKey::WebDavSwitchTitle
        | I18nKey::WebDavSwitchDescription
        | I18nKey::WebDavSwitchUseLocal
        | I18nKey::WebDavSwitchUseRemote
        | I18nKey::SyncTargetSwitchInProgress => crate::en_us::translate(key),

        I18nKey::Library => "Bibliothek",
        I18nKey::Subscription => "Abonnement",

        // Native macOS Menu
        I18nKey::Hide => "Lumen ausblenden",
        I18nKey::HideOthers => "Andere ausblenden",
        I18nKey::ShowAll => "Alle einblenden",
        I18nKey::Services => "Dienste",
        I18nKey::AllLiterature => "Alle Literatur",
        I18nKey::Uncategorized => "Unkategorisiert",
        I18nKey::Trash => "Papierkorb",
        I18nKey::Tags => "Tags",
        I18nKey::AllSubscription => "Alle Abonnements",
        I18nKey::Unread => "Ungelesen",
        I18nKey::StatusReading => "Lesend",
        I18nKey::StatusRead => "Gelesen",
        I18nKey::FolderNamePlaceholder => "Ordnername",
        I18nKey::TagNamePlaceholder => "Tag-Name",
        I18nKey::Version => "Version",
        I18nKey::EmptyFolder => "Ordner ist leer",
        I18nKey::NoMatchFound => "Keine Treffer gefunden",
        I18nKey::SearchBoxPlaceholder => "Literatur, Autoren oder Zeitschriften suchen...",
        I18nKey::ManualAdd => "Manuell hinzufügen",
        I18nKey::BibTeXImport => "BibTeX Import",
        I18nKey::DoiImport => "DOI Import",
        I18nKey::ArXivImport => "arXiv Import",
        I18nKey::DblpSearch => "DBLP Suche",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "Duplikate suchen",
        I18nKey::NewFolder => "Neuer Ordner",
        I18nKey::ExpandAllFolders => "Alle erweitern",
        I18nKey::CollapseAllFolders => "Alle einklappen",
        I18nKey::EmptyTrash => "Papierkorb leeren",
        I18nKey::Rename => "Umbenennen",
        I18nKey::Delete => "Löschen",
        I18nKey::NewSubscription => "Neues Abonnement",
        I18nKey::OpenInBrowser => "Im Browser öffnen",
        I18nKey::MarkAsRead => "Als gelesen markieren",
        I18nKey::MarkAsUnread => "Als ungelesen markieren",
        I18nKey::UpdateSubscription => "Aktualisieren",
        I18nKey::EditSubscription => "Abonnement bearbeiten",
        I18nKey::Unsubscribe => "Abbestellen",
        I18nKey::AddSubscription => "Abonnement hinzufügen",
        I18nKey::UpdateAllSubscriptions => "Alle Abonnements aktualisieren",
        I18nKey::SubscriptionUpdated => "Abonnement {} aktualisiert",
        I18nKey::SubscriptionUpdateFailed => "Aktualisierung von {} fehlgeschlagen: {}",
        I18nKey::NewSubFolder => "Unterordner erstellen",
        I18nKey::Edit => "Bearbeiten",
        I18nKey::Quit => "Beenden",
        I18nKey::PermanentDelete => "Endgültig löschen",
        I18nKey::CopyCitation => "Zitat kopieren",
        I18nKey::FetchFrom => "Abrufen von...",
        I18nKey::BatchFetchMetadata => "Metadaten stapelweise aktualisieren",
        I18nKey::AddTo => "Hinzufügen zu...",
        I18nKey::RestoreTo => "Wiederherstellen in...",
        I18nKey::RemoveFromFolder => "Aus Ordner entfernen",
        I18nKey::RevealInFinder => "Im Finder anzeigen",
        I18nKey::RevealInExplorer => "Im Explorer anzeigen",
        I18nKey::OpenPath => "Pfad öffnen",
        I18nKey::ReplaceFile => "Datei ersetzen",
        I18nKey::DeleteFile => "Datei löschen",
        I18nKey::Export => "Exportieren",
        I18nKey::ExportAnnotatedPdf => "PDF mit Anmerkungen exportieren",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF exportiert (mit Anmerkungen)",
        I18nKey::ExportAnnotatedPdfFailed => "Export des PDF mit Anmerkungen fehlgeschlagen",
        I18nKey::ExportAnnotatedPdfNoAnnotations => {
            "Dieses Dokument enthält keine Anmerkungen zum Exportieren"
        }
        I18nKey::ExportLibrary => "Bibliotheks-Backup exportieren",
        I18nKey::ExportLibrarySuccess => {
            "Exportiert: {} Literatur, {} Anhänge ({} übersprungen), {} Anmerkungen"
        }
        I18nKey::ExportLibraryFailed => "Bibliotheksexport fehlgeschlagen: {}",
        I18nKey::ExportLibrarySelectFolder => "Exportordner wählen",
        I18nKey::ImportLibrary => "Bibliothek importieren",
        I18nKey::ImportLibrarySuccess => {
            "Import abgeschlossen: {} Literatur-IDs wiederverwendet, {} neu nach Konflikt; {} Anhänge ({} beim Kopieren umbenannt, {} per Vorlage); {} Autoren wiederverwendet; {} Tags. Bei Bedarf Duplikate suchen."
        }
        I18nKey::ImportLibraryFailed => "Bibliotheksimport fehlgeschlagen: {}",
        I18nKey::ImportLibrarySelectPackage => "Exportpaket oder übergeordneten Ordner wählen",
        I18nKey::SelectNewFile => "Neue Datei wählen",
        I18nKey::Confirm => "OK",
        I18nKey::LoadingMetadata => "Metadaten werden abgerufen...",
        I18nKey::FetchFailed => "Abrufen fehlgeschlagen",
        I18nKey::Retry => "Wiederholen",
        I18nKey::Close => "Schließen",
        I18nKey::ConfirmFetch => "Jetzt abrufen",
        I18nKey::FetchFromSource => "Abrufen von {}",
        I18nKey::FetchPlaceholderDoi => "DOI eingeben",
        I18nKey::FetchPlaceholderArxiv => "arXiv-ID eingeben",
        I18nKey::FetchPlaceholderBibtex => "BibTeX einfügen",
        I18nKey::FetchPlaceholderDblp => "In DBLP suchen",
        I18nKey::FetchPlaceholderOpenAlex => "In OpenAlex suchen",
        I18nKey::NoContentOrInvalidFormat => "Inhalt leer oder ungültiges Format",
        I18nKey::ImportFailed => "Import fehlgeschlagen",

        I18nKey::LiteratureEditor => "Literatur-Editor",
        I18nKey::AuthorPlaceholder => "Autoren (kommagetrennt)",
        I18nKey::JournalPlaceholder => "Zeitschrift / Konferenz / Buch",
        I18nKey::Month => "Monat",
        I18nKey::Day => "Tag",
        I18nKey::Publisher => "Verlag",
        I18nKey::LocalData => "Lokale Daten",
        I18nKey::RemoteData => "Remote-Daten",
        I18nKey::SubscriptionEditor => "Abonnement-Editor",
        I18nKey::FeedName => "Name",
        I18nKey::FeedUrl => "URL",
        I18nKey::UpdateInterval => "Aktualisierungsintervall",
        I18nKey::SubscriptionNamePlaceholder => "Name",
        I18nKey::SubscriptionUrlPlaceholder => "RSS-URL",
        I18nKey::UpdateIntervalPlaceholder => "Intervall (Stunden)",
        I18nKey::Add => "Hinzufügen",

        I18nKey::SelectedSubscriptionCount => "{} Abonnements ausgewählt",
        I18nKey::AddToLibrary => "+ In Bibliothek übertragen",
        I18nKey::NoSubscriptionSelected => "Kein Abonnement ausgewählt",
        I18nKey::NoAbstract => "Keine Zusammenfassung verfügbar",

        I18nKey::CopyCitationTitle => "Zitat kopieren",
        I18nKey::Style => "Stil",
        I18nKey::Preview => "Vorschau",
        I18nKey::NoLiteratureSelectedForCitation => "Keine Literatur ausgewählt",
        I18nKey::CitationError => "Zitatgenerierung fehlgeschlagen",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "In die Zwischenablage kopiert",
        I18nKey::CitationSettings => "Zitier-Einstellungen",
        I18nKey::AbbreviateJournalInCitation => "Journalnamen in Zitaten abkürzen",

        I18nKey::Type => "Typ",
        I18nKey::TypeArticle => "Zeitschriftenartikel",
        I18nKey::TypeBook => "Buch",
        I18nKey::TypeConference => "Konferenzbeitrag",
        I18nKey::TypeThesis => "Abschlussarbeit",
        I18nKey::TypePreprint => "Preprint",
        I18nKey::TypeTechnicalReport => "Technischer Bericht",
        I18nKey::TypeWebpage => "Webseite",
        I18nKey::TypeOther => "Andere",
        I18nKey::Title => "Titel",
        I18nKey::Authors => "Autoren",
        I18nKey::Journal => "Zeitschrift",
        I18nKey::Year => "Jahr",
        I18nKey::Volume => "Vol.",
        I18nKey::Issue => "No.",
        I18nKey::Pages => "Pages",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::Abstract => "Zusammenfassung",
        I18nKey::Notes => "Notizen",
        I18nKey::Attachments => "Anhänge",
        I18nKey::Folders => "Ordner",
        I18nKey::NoLiteratureSelected => "Keine Literatur ausgewählt",
        I18nKey::SelectedCount => "{} Einträge ausgewählt",
        I18nKey::MainFile => "Hauptdatei",
        I18nKey::Attachment => "Anhang",
        I18nKey::SetAsMainFile => "Als Hauptdatei festlegen",
        I18nKey::SetAsAttachment => "Als Anhang festlegen",
        I18nKey::Expand => "Alle ausklappen ↓",
        I18nKey::Collapse => "Einklappen ↑",
        I18nKey::Publication => "Veröffentlichung",
        I18nKey::PublicationAbbreviation => "Zeitschriften-Abkürzung",
        I18nKey::RelatedLiterature => "Verwandte Literatur",
        I18nKey::AddCitation => "Zitat hinzufügen",
        I18nKey::References => "Referenzen",
        I18nKey::CitedBy => "Zitiert von",
        I18nKey::Settings => "Einstellungen",
        I18nKey::Language => "Sprache",
        I18nKey::Appearance => "Aussehen",
        I18nKey::UiScale => "UI Skalierung",
        I18nKey::LogLevel => "Log Level",
        I18nKey::NotificationLevel => "Benachrichtigungsstufe",
        I18nKey::ThemeStyle => "Themenstil",
        I18nKey::Theme => "Thema",
        I18nKey::Dark => "Dunkel",
        I18nKey::Light => "Hell",
        I18nKey::System => "System",
        I18nKey::General => "Allgemein",
        I18nKey::SyncReady => "Bereit",
        I18nKey::SyncDisabled => "Deaktiviert",
        I18nKey::SyncRunning => "Synchronisierung läuft…",
        I18nKey::SyncSetupRequired => "Synchronisierungsziel einrichten",
        I18nKey::SyncDetails => "Details",
        I18nKey::SyncOperationFailed => {
            "Synchronisierung fehlgeschlagen. Erneut versuchen oder Protokoll prüfen."
        }
        I18nKey::SyncTargetChanged => {
            "Synchronisierungsziel oder Einstellungen geändert. Erneut speichern und bestätigen."
        }
        I18nKey::SyncLocalChanged => "Lokale Daten geändert. Erneut prüfen und bestätigen.",
        I18nKey::SyncRemoteChanged => "Remote-Daten geändert oder Version unklar. Erneut prüfen.",
        I18nKey::SyncUnsupported => {
            "Das Backend unterstützt diesen sicheren Vorgang nicht. Es wurde nichts geschrieben."
        }
        I18nKey::SyncLocalUnavailable => {
            "Lokale Datei oder Datensatz nicht verfügbar. Prüfen und erneut versuchen."
        }
        I18nKey::SyncRemoteRecordMissing => {
            "Erwartete Datensätze fehlen auf dem Server. Lokale Daten bleiben erhalten. Ziel prüfen und gegebenenfalls die Richtung erneut bestätigen."
        }
        I18nKey::SyncRemoteMissing => {
            "Remote-Datei fehlt. Vorhandene lokale Daten bleiben erhalten."
        }
        I18nKey::SyncConflictChanged => {
            "Der Datensatz oder Konflikt wurde geändert. Prüfen und bestätigen Sie die aktualisierten Inhalte erneut."
        }
        I18nKey::SyncConflictMissing => "Der Konflikt besteht nicht mehr. Status aktualisieren.",
        I18nKey::SyncSetupInterrupted => {
            "Zielwechsel unterbrochen oder durch neue Einstellungen ersetzt. Erneut bestätigen."
        }
        I18nKey::SyncSetupComplete => "Synchronisierungsziel gewechselt",
        I18nKey::SyncTestDatabaseFirst => "Zuerst die aktuellen Datenbankeinstellungen testen",
        I18nKey::SyncTestWebDavFirst => "Zuerst die aktuellen WebDAV-Einstellungen testen",
        I18nKey::SyncAuthorizeDriveFirst => {
            "Zuerst die aktuellen Google-Drive-Einstellungen autorisieren"
        }
        I18nKey::SyncKeepLocal => "Lokal behalten",
        I18nKey::SyncTakeRemote => "Remote-Version verwenden",
        I18nKey::SyncErrorBackend => {
            "Synchronisierungsdienst deaktiviert oder Einstellungen nicht verfügbar."
        }
        I18nKey::SyncErrorList => {
            "Remote-Dateiliste nicht lesbar. Verbindung prüfen und erneut versuchen."
        }
        I18nKey::SyncErrorTransfer => {
            "Dateiübertragung unvollständig. Verbindung oder Berechtigungen prüfen."
        }
        I18nKey::SyncStageDownload => "Download",
        I18nKey::SyncStageUpload => "Upload",
        I18nKey::SyncStageFiles => "Anhangverarbeitung",
        I18nKey::SyncStageSetup => "Verbindungseinrichtung",
        I18nKey::SyncErrorNetwork => "Netzwerkverbindung fehlgeschlagen oder Zeitüberschreitung",
        I18nKey::SyncErrorAuthentication => {
            "Authentifizierung fehlgeschlagen oder Zugriff verweigert"
        }
        I18nKey::SyncErrorPermission => "Keine Schreibberechtigung",
        I18nKey::SyncErrorDiskFull => "Nicht genügend Speicherplatz",
        I18nKey::SyncErrorData => "Inkompatibles Datenformat oder Datenbankschema",
        I18nKey::SyncStateReadFailed => {
            "Synchronisierungsstatus konnte nicht gelesen werden. Prüfen Sie die Protokolle und versuchen Sie es erneut."
        }
        I18nKey::SyncNoHistory => "Noch kein Synchronisierungsverlauf.",
        I18nKey::SyncErrorSummary => {
            "Synchronisierungsergebnis nicht gespeichert. Lokalen Speicher prüfen."
        }
        I18nKey::SyncConfirmClearLocalDb => {
            "Achtung: Innerhalb von 30 Sekunden erneut klicken, um die lokale Datenbank zu leeren"
        }
        I18nKey::SyncConfirmClearLocalFiles => {
            "Achtung: Innerhalb von 30 Sekunden erneut klicken, um lokale Dateien zu entfernen"
        }
        I18nKey::SyncConfirmClearRemoteDb => {
            "Achtung: Innerhalb von 30 Sekunden erneut klicken, um die Remote-Datenbank zu leeren"
        }
        I18nKey::SyncConfirmClearRemoteFiles => {
            "Achtung: Innerhalb von 30 Sekunden erneut klicken, um Remote-Dateien zu entfernen"
        }
        I18nKey::SyncLocalDbCleared => "Lokale Datenbank geleert",
        I18nKey::SyncLocalFilesTrashed => "Lokale Dateien in den Papierkorb verschoben",
        I18nKey::SyncMaintenanceStarted => "Vorgang gestartet; Protokoll prüfen: {}",
        I18nKey::SyncLocalCheckComplete => {
            "Lokale Dateiprüfung abgeschlossen: {} geprüft, {} fehlen"
        }
        I18nKey::SyncRemoteVersion => "Remote-Version",
        I18nKey::SyncLocalHash => "Lokale Prüfsumme",
        I18nKey::SyncFieldOther => "Anderes Feld",
        I18nKey::SyncFieldName => "Name",
        I18nKey::SyncFieldRead => "Gelesen",
        I18nKey::SyncFieldAdded => "Zur Bibliothek hinzugefügt",
        I18nKey::SyncFieldDeleted => "Gelöscht",
        I18nKey::SyncFieldSize => "Dateigröße",
        I18nKey::SyncFieldOrder => "Reihenfolge",
        I18nKey::SyncFieldDate => "Datum",
        I18nKey::SyncFieldInterval => "Aktualisierungsintervall",
        I18nKey::SyncFieldReference => "Verknüpfter Datensatz",
        I18nKey::SyncFieldGeometry => "Position und Bereich",
        I18nKey::SyncFieldColor => "Farbe",
        I18nKey::SyncFieldRating => "Bewertung",
        I18nKey::SyncYes => "Ja",
        I18nKey::SyncNo => "Nein",
        I18nKey::SyncReadingStatus => "Lesestatus",
        I18nKey::SyncToRead => "Zu lesen",
        I18nKey::Sync => "Synchronisation",
        I18nKey::About => "Über",
        I18nKey::Cancel => "Abbrechen",
        I18nKey::Save => "Speichern",
        I18nKey::LibrarySettings => "Bibliothek-Einstellungen",
        I18nKey::AttachmentDir => "Anhang-Verzeichnis",
        I18nKey::AttachmentDirDesc => "PDFs und Anhänge werden hier gespeichert",
        I18nKey::DatabaseDir => "Datenbank-Verzeichnis",
        I18nKey::DatabaseDirDesc => "Speicherort der Datenbankdateien",
        I18nKey::FilenameTemplate => "Filename Template",
        I18nKey::FilenameTemplateDesc => {
            "Custom renaming rules for attachments. Available variables: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}. Supports using '/' for folder hierarchy."
        }
        I18nKey::GeneralOptions => "Allgemeine Optionen",
        I18nKey::AboutDesc => "Hochleistungs-Literaturverwaltung auf GPUI-Basis.",
        I18nKey::BatchRename => "Batch Rename",
        I18nKey::BatchRenameCompleted => {
            "Stapelumbenennung abgeschlossen: {} erfolgreich, {} übersprungen"
        }
        I18nKey::BatchRenameCompletedWithFailures => {
            "Stapelumbenennung abgeschlossen: {} erfolgreich, {} übersprungen, {} fehlgeschlagen. {}"
        }
        I18nKey::BatchRenameFailed => "Stapelumbenennung konnte nicht fortgesetzt werden: {}",
        I18nKey::BatchRenameSourceNotRegularFile => {
            "Quelldatei fehlt oder ist keine reguläre Datei: {}"
        }
        I18nKey::BatchRenameSourceNameUnreadable => "Quelldateiname kann nicht gelesen werden",
        I18nKey::BatchRenameTargetExists => "Zieldatei ist bereits vorhanden: {}",
        I18nKey::BatchRenameRenameFailed => "Umbenennen der Datei fehlgeschlagen: {}",
        I18nKey::BatchRenameSaveFailed => {
            "Dateien wurden umbenannt, aber Datensätze nicht gespeichert; Fortsetzung nicht möglich: {}"
        }
        I18nKey::CleanupOrphanedFiles => "Cleanup Orphaned Files",
        I18nKey::Copyright => "© 2026 Lumen. Alle Rechte vorbehalten.",
        // Sort
        I18nKey::SortBy => "Sortieren",
        I18nKey::SortByTitle => "Titel",
        I18nKey::SortByAuthor => "Autor",
        I18nKey::SortByYear => "Jahr",
        I18nKey::SortByJournal => "Zeitschrift",
        I18nKey::SortByDateAdded => "Hinzugefügt am",
        I18nKey::SortBySubscriptionSource => "Abonnementquelle",
        I18nKey::SortAscending => "Aufsteigend",
        I18nKey::SortDescending => "Absteigend",

        I18nKey::UpdatedAt => "Aktualisiert am",

        // Sync
        I18nKey::FileSyncLastRun => "Letzte Dateisynchronisierung",
        I18nKey::FileSyncSummaryUnavailable => "Dateisync-Zusammenfassung nicht verfügbar",
        I18nKey::FileSyncNeedsAttention => {
            "Dateisync erfordert Aufmerksamkeit: Konflikte, Abweichungen oder unwiederherstellbare Objekte"
        }
        I18nKey::FileSyncWaitingStatus => {
            "Anhänge warten auf ein geöffnetes Dokument, ausstehende Einträge oder Downloads bei Bedarf"
        }
        I18nKey::SyncSkippedBusy => "Synchronisierung läuft bereits, Anfrage nicht gestartet",
        I18nKey::SyncUploaded => "Hochgeladen",
        I18nKey::SyncDownloaded => "Heruntergeladen",
        I18nKey::SyncDeleted => "Gelöscht",
        I18nKey::SyncFailures => "Fehler",
        I18nKey::SyncWaiting => "Wartend",
        I18nKey::SyncPendingDownload => "Ausstehender Download",
        I18nKey::SyncUnknownDivergence => "Abweichungen",
        I18nKey::SyncUnrecoverable => "Nicht behebbar",
        I18nKey::DatabaseSyncNeedsSetup => "Synchronisierungsrichtung wählen",
        I18nKey::DatabaseSyncSetupDescription => {
            "Die gewählte Kopie ersetzt alle Lumen-Daten am Ziel, einschließlich dort einzigartiger Einträge. Anhänge bleiben erhalten; fehlende Dateien folgen den Download-Einstellungen. Vor dem Ersetzen der Cloud die Synchronisierung anderer Geräte stoppen und sie anschließend mit der Cloud-Kopie verbinden. Abbrechen behält die Daten bei."
        }
        I18nKey::DatabaseSyncUseLocal => "Cloud durch lokal ersetzen",
        I18nKey::DatabaseSyncUseRemote => "Lokal durch Cloud ersetzen",
        I18nKey::DatabaseSyncSetupComplete => "Datenbank ersetzt; Synchronisierung fortgesetzt",
        I18nKey::DatabaseSyncConflict => "Konflikte bei der Datenbanksynchronisierung",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "Keine darstellbaren Inhaltsunterschiede gefunden, aber die Synchronisierungsversionen stehen in Konflikt. Wählen Sie die zu behaltenden Daten."
        }
        I18nKey::DatabaseSyncPartialFailure => "Datenbanksynchronisierung teilweise fehlgeschlagen",
        I18nKey::DatabaseSyncPendingCount => "Ausstehende neue Änderungen",
        I18nKey::DatabaseSyncPendingLocalChanges => {
            "Neue lokale Änderungen während der Synchronisierung warten noch"
        }
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "Remote-Datenversionen liegen unter der lokalen Sync-Baseline (möglicher Server-Rollback); lokale Daten wurden nicht überschrieben — bitte Server-Backup prüfen"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "Versionsrückfälle",
        I18nKey::DatabaseSyncError => "Fehler bei der Datenbanksynchronisierung",
        I18nKey::DatabaseSyncUploaded => "Hochgeladen",
        I18nKey::DatabaseSyncDownloaded => "Heruntergeladen",
        I18nKey::DatabaseSyncConflictsCount => "Konflikte",
        I18nKey::DatabaseSyncFailuresCount => "Fehler",
        I18nKey::TestConnection => "Verbindung testen",
        I18nKey::WebDavSettings => "WebDAV Einstellungen",
        I18nKey::EnableWebDav => "WebDAV aktivieren",
        I18nKey::DatabaseSettings => "Datenbankeinstellungen",
        I18nKey::EndpointUrl => "Server-Adresse",
        I18nKey::Username => "Benutzername",
        I18nKey::Password => "Passwort",
        I18nKey::RemotePath => "Remote-Pfad",
        I18nKey::Host => "Host",
        I18nKey::Port => "Port",
        I18nKey::DatabaseName => "Datenbankname",
        I18nKey::EnableSSL => "SSL aktivieren",
        I18nKey::UseRemoteDatabase => "Remote-Datenbank verwenden",
        I18nKey::ConnectionSuccess => "Verbindung erfolgreich",
        I18nKey::ConnectionFailed => "Verbindung fehlgeschlagen",
        I18nKey::SearchOrCreateTags => "Tags suchen oder erstellen...",
        I18nKey::CreateTag => "Tag erstellen",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "PDF-Viewer Einstellungen",
        I18nKey::PdfViewerSettingsDesc => "Anwendung zum Öffnen von PDF-Dateien anpassen",
        I18nKey::UseCustomPdfViewer => "Benutzerdefinierten PDF-Viewer verwenden",
        I18nKey::PdfViewerPathMacos => "macOS Anwendung",
        I18nKey::PdfViewerPathWindows => "Windows Programm",
        I18nKey::SelectMetadataCandidate => "Wählen Sie den besten Metadaten-Kandidaten aus",

        I18nKey::NetworkProxySettings => "Network Proxy",
        I18nKey::EnableProxyServer => "Enable Custom Proxy Server",
        I18nKey::ProxyAddress => "Proxy Server Address",
        I18nKey::ProxyDesc => "Supports HTTP, HTTPS or SOCKS5 protocol, e.g. http://127.0.0.1:7890",

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "Datei nicht gefunden",
        I18nKey::FileNotFoundMsg => "Pfad {:?} existiert nicht",
        I18nKey::DataConsistentTitle => "Daten konsistent",
        I18nKey::DataConsistentMsg => {
            "Die abgerufenen Metadaten sind identisch mit den lokalen Daten. Keine Zusammenführung erforderlich."
        }
        I18nKey::LiteratureMergedMsg => "\"{}\" wurde zusammengeführt.",

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "Diese Literatur hat keine arXiv-ID oder verwandten Link. Metadaten können nicht von arXiv abgerufen werden."
        }
        I18nKey::FetchFailedDblp => {
            "Der Titel der Literatur ist leer. Suche auf DBLP nicht möglich."
        }
        I18nKey::FetchFailedCrossref => {
            "Diese Literatur hat kein DOI-Feld oder es ist leer. Metadaten können nicht von Crossref abgerufen werden."
        }
        I18nKey::FetchFailedOpenAlex => {
            "DOI und Titel sind beide leer. Suche auf OpenAlex nicht möglich."
        }

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "Batch-Metadaten-Update ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "Übersetzungseinstellungen",
        I18nKey::TranslationSettingsDesc => {
            "Konfigurieren Sie die Übersetzungs-Engine und API-Schlüssel für den PDF-Reader."
        }
        I18nKey::TranslationEngine => "Übersetzungs-Engine",
        I18nKey::TranslationSettingsTab => "Übersetzung",
        I18nKey::NoApiKeyRequired => {
            "Diese Engine benötigt keinen API-Schlüssel und kann direkt verwendet werden."
        }
        I18nKey::AiBackend => "KI-Backend",
        I18nKey::NiuTransApiKey => "NiuTrans API-Schlüssel",
        I18nKey::GoogleApiKey => "Google Cloud API-Schlüssel",
        I18nKey::BaiduApiKey => "Baidu AppID#Key",
        I18nKey::YoudaoApiKey => "Youdao AppID#Key",
        I18nKey::DeepLApiKey => "DeepL API-Schlüssel",
        I18nKey::AiApiKey => "AI API-Schlüssel",
        I18nKey::AiApiBase => "API Basis-URL",
        I18nKey::AiModel => "Modell",
        I18nKey::AiTemperature => "Temperatur",
        I18nKey::AiMaxTokens => "Max. Token",
        I18nKey::AiContextWindow => "Kontextfenster",
        I18nKey::AiCompressionStrategy => "Kompressionsstrategie",
        I18nKey::SlidingWindow => "Schiebefenster",
        I18nKey::SummaryCompression => "Zusammenfassung",
        I18nKey::AiBackendName => "Name",
        I18nKey::AiBackendType => "Typ",
        I18nKey::AiAddBackend => "Backend hinzufügen",
        I18nKey::AiActive => "Aktiv",
        I18nKey::AiNoBackends => "Keine KI-Backends konfiguriert",
        I18nKey::TargetLanguage => "Zielsprache",
        I18nKey::EngineGoogleFree => "Google (kostenlos)",
        I18nKey::EngineBingFree => "Bing (kostenlos)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "NiuTrans",
        I18nKey::EngineBaidu => "Baidu",
        I18nKey::EngineYoudao => "Youdao",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "KI",
        I18nKey::AiBackendsSettingsTab => "KI-Backends",
        I18nKey::AiChatSettingsTab => "KI-Chat",
        I18nKey::DefaultSystemPrompt => "Standard-Systemprompt",
        I18nKey::BackendSelection => "Backend-Auswahl",
        I18nKey::ActiveBackend => "Aktives Backend",
        I18nKey::EnableThinking => "Denken aktivieren",
        I18nKey::InternalReaderDesc => {
            "Wenn der externe Reader deaktiviert ist, wird die PDF mit dem integrierten Reader geöffnet"
        }
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "Notizen bearbeiten (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "Unbenanntes Lesezeichen",
        I18nKey::SelectMacosPdfReader => "macOS PDF-Reader auswählen",
        I18nKey::SelectWindowsPdfReader => "Windows PDF-Reader auswählen",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "Notizinhalt eingeben...",
        I18nKey::ViewNote => "Notiz anzeigen",
        I18nKey::AddNote => "Notiz hinzufügen",
        I18nKey::Highlight => "Hervorheben",
        I18nKey::Underline => "Unterstreichen",
        I18nKey::LoadingOutline => "Gliederung wird geladen...",
        I18nKey::NoOutline => "Dieses Dokument hat keine Gliederung",
        I18nKey::RectangleAnnotation => "Rechteck",
        I18nKey::PageRange => "Seite {}-{}",
        I18nKey::SinglePage => "Seite {}",
        I18nKey::SelectTextToTranslate => "Text zum Übersetzen auswählen",
        I18nKey::Translate => "Übersetzen",
        I18nKey::OriginalSection => "Original",
        I18nKey::TranslationSection => "Übersetzung",
        I18nKey::Translating => "Übersetzen...",
        I18nKey::TranslationPending => "Übersetzung ausstehend",
        I18nKey::NoNotes => "Keine Notizen",
        I18nKey::CopyAsImage => "Als Bild kopieren",
        I18nKey::PdfEngineError => "PDF-Rendering-Engine Fehler",
        I18nKey::TranslationNotImplemented => "Übersetzung nicht implementiert",
        I18nKey::CreatePip => "Neues PiP",
        I18nKey::DeletePage => "Seite löschen",
        I18nKey::SaveAsImage => "Als Bild speichern",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "AI-Chat",
        I18nKey::NewChat => "Neuer Chat",
        I18nKey::ChatInputPlaceholder => "Nachricht eingeben...",
        I18nKey::NoChatSessions => "Keine Chats",
        I18nKey::DeleteChat => "Chat löschen",
        I18nKey::SendSelection => "Auswahl senden",
        I18nKey::QuoteLabel => "Zitat",
        I18nKey::AttachFile => "Datei anhängen",
        I18nKey::NoAttachments => "Keine Anhänge",
        I18nKey::AiThinking => "Denke nach...",
        I18nKey::BackToSessions => "Zurück zur Liste",
        I18nKey::EditSystemPrompt => "System-Prompt bearbeiten",
        I18nKey::DefaultChatTitle => "Chat",
        I18nKey::ChatSessionDeleted => "Chat gelöscht",

        // PDF Search
        I18nKey::SearchInPdf => "PDF durchsuchen",
        I18nKey::SearchInputPlaceholder => "Suchbegriffe eingeben...",
        I18nKey::SyncMetadataTab => "Metadaten-Synchronisation",
        I18nKey::EnableGoogleDrive => "Google Drive aktivieren",
        I18nKey::GoogleDriveDesc => "Anhänge mit Google Drive synchronisieren",
        I18nKey::ClientId => "Client-ID",
        I18nKey::ClientSecret => "Client-Geheimnis",
        I18nKey::Authorize => "Autorisieren",
        I18nKey::DataManagement => "Data Management",
        I18nKey::ClearLocalDb => "Clear Local Database",
        I18nKey::ClearLocalFiles => "Clear Local Files",
        I18nKey::CheckLocalFiles => "Check Local Files",
        I18nKey::ClearCloudDb => "Clear Cloud Database",
        I18nKey::ClearCloudFiles => "Clear Cloud Files",

        I18nKey::AttachmentDownloading => {
            "Anhangsdatei wird aus dem Remotespeicher heruntergeladen..."
        }
        I18nKey::AttachmentPendingDownloadNotice => {
            "Für den Anhang liegt ein ausstehender On-Demand-Synchronisierungsstatus vor"
        }
        I18nKey::AttachmentUnrecoverableMissingNotice => {
            "Remote-Objekt existiert nicht; Datei kann nicht wiederhergestellt werden"
        }
        I18nKey::AttachmentFileConflictNotice => {
            "Lokale und Remote-Datei wurden geändert; automatisches Überschreiben verhindert"
        }
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "Fehlende Baseline oder abweichender Inhalt; Überschreiben verhindert"
        }
        I18nKey::AttachmentRestoreFailedNotice => {
            "Wiederherstellung fehlgeschlagen; bitte Verbindung und Rechte prüfen"
        }
        I18nKey::AttachmentOpenFailedNotice => {
            "Öffnen des Anhangs mit dem externen Programm fehlgeschlagen"
        }
    }
}
