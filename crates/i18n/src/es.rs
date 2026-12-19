use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::TypeBooklet => "Folleto",
        I18nKey::TypeInBook => "Parte de libro",
        I18nKey::TypeInCollection => "Capítulo de libro",
        I18nKey::TypeManual => "Manual",
        I18nKey::TypeMastersThesis => "Tesis de maestría",
        I18nKey::TypePhdThesis => "Tesis doctoral",
        I18nKey::TypeProceedings => "Actas de conferencia",
        I18nKey::TypeUnpublished => "Obra inédita",
        I18nKey::PublicationJournalName => "Nombre de revista",
        I18nKey::PublicationConferenceName => "Nombre de conferencia",
        I18nKey::PublicationBookName => "Título del libro",
        I18nKey::PublicationGenericName => "Nombre de publicación",
        I18nKey::PublicationConferenceAbbreviation => "Abreviatura de conferencia",
        I18nKey::PublicationGenericAbbreviation => "Abreviatura de publicación",
        I18nKey::ReviewConference => "Conferencia",
        I18nKey::ReviewCustomFolder => "Carpeta personalizada",
        I18nKey::ReviewCCFRank => "Clasificación CCF",
        I18nKey::ReviewJCRRank => "Cuartil JCR",
        I18nKey::ReviewCASRank => "División CAS",

        I18nKey::ReviewApply => "Aplicar selección",
        I18nKey::ReviewSelectSource => "Elija la fuente que desea usar",
        I18nKey::ReviewWholeRecord => {
            "La elección se aplica al registro completo, incluido su estado de eliminación. Los demás registros relacionados se tratan por separado."
        }
        I18nKey::ReviewWholeFile => {
            "La elección se aplica solo a este adjunto. Los conflictos de base de datos se tratan por separado."
        }
        I18nKey::ReviewInvalidRecord => {
            "No se pudo interpretar el registro y se ha conservado. Recargue o consulte el registro de errores."
        }
        I18nKey::ReviewUnavailable => "Aún no disponible para mostrar",
        I18nKey::ReviewAnnotations => "Anotaciones",
        I18nKey::ReviewRecordedFileSize => "Tamaño en el registro local",
        I18nKey::ReviewRecordedHash => "Hash local al detectar el conflicto",
        I18nKey::ReviewSyncItems => "Elementos pendientes: {}",
        I18nKey::ReviewFilePreviewNote => {
            "Las vistas previas de PDF aún no están disponibles. Desconocer el nombre o tamaño remoto no significa que falte el archivo."
        }
        I18nKey::ReviewReferencesReadFailed => {
            "No se pudieron leer las referencias locales. Se conserva el contenido anterior. Recargue los datos."
        }

        I18nKey::ReviewMergeBusy => {
            "Ya hay una fusión en segundo plano. Espere a que termine y recargue."
        }
        I18nKey::ReviewDuplicate => "Fusión de duplicados",
        I18nKey::ReviewA => "Publicación A",
        I18nKey::ReviewB => "Publicación B",
        I18nKey::ReviewMaster => "Registro principal",
        I18nKey::ReviewUseAsMaster => "Usar como principal",
        I18nKey::ReviewMerge => "Fusionar registros",
        I18nKey::ReviewMergePartial => {
            "Es posible que algunas operaciones hayan terminado. No hay reversión ni reintento automático. Cierre esta vista, revise la biblioteca y vuelva a buscar duplicados."
        }
        I18nKey::ReviewMergeChanged => {
            "No se pudieron verificar los registros o los adjuntos seleccionados. Recargue y revise antes de volver a intentarlo. La fusión no ha comenzado."
        }
        I18nKey::ReviewReload => "Recargar",
        I18nKey::ReviewMergeFailure => "Fusión incompleta. Etapa fallida:",
        I18nKey::ReviewRelations => "Trasladar datos relacionados",
        I18nKey::ReviewNoFieldDifferences => {
            "Los metadatos coinciden; el contenido relacionado aún requiere confirmación"
        }
        I18nKey::ReviewComplexPlaceholder => {
            "Las vistas previas de notas y anotaciones aún no están disponibles. Se aplican las reglas de traslado existentes."
        }
        I18nKey::ReviewMembers => "Quedan {} registros en este grupo",
        I18nKey::ReviewProcessing => "Procesando",

        I18nKey::ReviewSkip => "Omitir elemento",
        I18nKey::ReviewFailed => "Error",

        I18nKey::ReviewTitle => "Comparación de publicaciones",
        I18nKey::ReviewBack => "Volver a la lista",
        I18nKey::ReviewDifferences => "Campos diferentes",
        I18nKey::ReviewFetched => "Datos obtenidos",
        I18nKey::ReviewUntitled => "Sin título",
        I18nKey::ReviewEmpty => "Ninguno",
        I18nKey::ReviewBibtexEditor => "Editores",
        I18nKey::ReviewBibtexSource => "Fuente BibTeX",
        I18nKey::ReviewOriginalBooktitle => "Título original de las actas",
        I18nKey::ReviewOrganization => "Organización",
        I18nKey::BibtexChapter => "Capítulo",
        I18nKey::BibtexSchool => "Institución académica",
        I18nKey::BibtexInstitution => "Institución",
        I18nKey::BibtexNote => "Nota BibTeX",
        I18nKey::BibtexMissingFields => "Faltan campos obligatorios",
        I18nKey::ReviewOnlyDifferences => "Solo diferencias",
        I18nKey::ReviewMetadata => "Comparación de metadatos",
        I18nKey::ReviewPending => "Pendiente",
        I18nKey::ReviewSaveFailed => {
            "No se pudo guardar. Sus elecciones se conservan. Revise el registro antes de volver a intentarlo."
        }

        I18nKey::SyncDocumentOpen => {
            "El PDF está abierto. Actualización aplazada; cierre el documento y reintente."
        }
        I18nKey::SyncLegacyRecovery => {
            "Se desconoce el servidor de este registro de recuperación antiguo. Los archivos se conservan para revisarlos; la sobrescritura del servidor actual está desactivada."
        }
        I18nKey::SyncFileMissing => "El archivo adjunto no existe localmente ni en el servidor",
        I18nKey::SyncFileInvalidMetadata => {
            "Metadatos del adjunto no válidos o referencia bibliográfica inexistente"
        }
        I18nKey::SyncFileUnavailable => {
            "No se puede acceder al adjunto local; compruebe permisos y tipo de archivo"
        }
        I18nKey::SyncLiteratureLabel => "Referencia",
        I18nKey::SyncAttachmentLabel => "Adjunto",
        I18nKey::SyncLocalPathLabel => "Ruta local",
        I18nKey::SyncRemoteTargetLabel => "Destino remoto",
        I18nKey::SyncObjectPathLabel => "Ruta del objeto",
        I18nKey::SyncRunLabel => "Sincronización",
        I18nKey::SyncRecoveryRequired => {
            "Actualización incompleta. Se conservan el original y la descarga; revise la carpeta de recuperación."
        }
        I18nKey::SyncRetainedFiles => "Mostrar archivos conservados",
        I18nKey::SyncPdfUpdateWarning => {
            "El PDF remoto puede tener otra distribución; las anotaciones no se migran automáticamente. Los documentos abiertos se cerrarán y volverán a abrirse tras actualizar correctamente."
        }

        I18nKey::SyncRecheckRequired => "Es necesario revisar la sincronización de adjuntos",
        I18nKey::SyncCancelled => "Espera cancelada",

        I18nKey::SyncReplaceLocalWithRemote => "Reemplazar local con remoto",
        I18nKey::SyncReplaceRemoteWithLocal => "Reemplazar remoto con local",
        I18nKey::SyncConfirmReplacement => "Confirmar reemplazo de sincronización",
        I18nKey::SyncReplacementSavedTarget => {
            "Usa el destino guardado. Active y guarde los ajustes correspondientes antes de reemplazar datos."
        }
        I18nKey::SyncSaveBeforeReplacement => {
            "Guarde y active los ajustes de sincronización y espere a que se apliquen."
        }
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV solo sincroniza archivos adjuntos. En un dispositivo nuevo, conecte la base de metadatos o importe una copia de la biblioteca primero."
        }
        I18nKey::SyncQueued => "Esperando la sincronización anterior",
        I18nKey::SyncCancelWaiting => "Cancelar espera",
        I18nKey::SyncChooseDirection => "Elegir dirección",

        I18nKey::WebDavSwitchTitle
        | I18nKey::WebDavSwitchDescription
        | I18nKey::WebDavSwitchUseLocal
        | I18nKey::WebDavSwitchUseRemote
        | I18nKey::SyncTargetSwitchInProgress => crate::en_us::translate(key),

        I18nKey::Library => "Biblioteca",
        I18nKey::Subscription => "Suscripción",

        // Native macOS Menu
        I18nKey::Hide => "Ocultar Lumen",
        I18nKey::HideOthers => "Ocultar otros",
        I18nKey::ShowAll => "Mostrar todo",
        I18nKey::Services => "Servicios",
        I18nKey::AllLiterature => "Toda la literatura",
        I18nKey::Uncategorized => "Sin clasificar",
        I18nKey::Trash => "Papelera",
        I18nKey::Tags => "Tags",
        I18nKey::AllSubscription => "Todas las suscripciones",
        I18nKey::Unread => "No leído",
        I18nKey::StatusReading => "Leyendo",
        I18nKey::StatusRead => "Leído",
        I18nKey::FolderNamePlaceholder => "Nombre de la carpeta",
        I18nKey::TagNamePlaceholder => "Nombre de la etiqueta",
        I18nKey::Version => "Versión",
        I18nKey::EmptyFolder => "La carpeta está vacía",
        I18nKey::NoMatchFound => "No se encontraron coincidencias",
        I18nKey::SearchBoxPlaceholder => "Buscar artículos, autores o revistas...",
        I18nKey::ManualAdd => "Añadir manualmente",
        I18nKey::BibTeXImport => "Importar BibTeX",
        I18nKey::DoiImport => "Importar DOI",
        I18nKey::ArXivImport => "Importar arXiv",
        I18nKey::DblpSearch => "Buscar en DBLP",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "Buscar duplicados",
        I18nKey::NewFolder => "Nueva carpeta",
        I18nKey::ExpandAllFolders => "Expandir todo",
        I18nKey::CollapseAllFolders => "Contraer todo",
        I18nKey::EmptyTrash => "Vaciar papelera",
        I18nKey::Rename => "Renombrar",
        I18nKey::Delete => "Eliminar",
        I18nKey::NewSubscription => "Nueva suscripción",
        I18nKey::OpenInBrowser => "Abrir en el navegador",
        I18nKey::MarkAsRead => "Marcar como leído",
        I18nKey::MarkAsUnread => "Marcar como no leído",
        I18nKey::UpdateSubscription => "Actualizar",
        I18nKey::EditSubscription => "Editar suscripción",
        I18nKey::Unsubscribe => "Anular suscripción",
        I18nKey::AddSubscription => "Añadir suscripción",
        I18nKey::UpdateAllSubscriptions => "Actualizar todas las suscripciones",
        I18nKey::SubscriptionUpdated => "Suscripción {} actualizada",
        I18nKey::SubscriptionUpdateFailed => "Error al actualizar {}: {}",
        I18nKey::NewSubFolder => "Nueva subcarpeta",
        I18nKey::Edit => "Editar",
        I18nKey::Quit => "Salir",
        I18nKey::PermanentDelete => "Eliminar permanentemente",
        I18nKey::CopyCitation => "Copiar cita",
        I18nKey::FetchFrom => "Obtener de...",
        I18nKey::BatchFetchMetadata => "Actualización por lotes de metadatos",
        I18nKey::AddTo => "Añadir a...",
        I18nKey::RestoreTo => "Restaurar en...",
        I18nKey::RemoveFromFolder => "Quitar de la carpeta",
        I18nKey::RevealInFinder => "Mostrar en Finder",
        I18nKey::RevealInExplorer => "Mostrar en el Explorador",
        I18nKey::OpenPath => "Abrir ruta",
        I18nKey::ReplaceFile => "Reemplazar archivo",
        I18nKey::DeleteFile => "Eliminar archivo",
        I18nKey::Export => "Exportar",
        I18nKey::ExportAnnotatedPdf => "Exportar PDF con anotaciones",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF exportado (con anotaciones)",
        I18nKey::ExportAnnotatedPdfFailed => "Error al exportar el PDF anotado",
        I18nKey::ExportAnnotatedPdfNoAnnotations => {
            "Este documento no tiene anotaciones para exportar"
        }
        I18nKey::ExportLibrary => "Exportar copia de seguridad de la biblioteca",
        I18nKey::ExportLibrarySuccess => {
            "Exportado: {} literaturas, {} adjuntos ({} omitidos), {} anotaciones"
        }
        I18nKey::ExportLibraryFailed => "Error al exportar la biblioteca: {}",
        I18nKey::ExportLibrarySelectFolder => "Seleccionar carpeta de exportación",
        I18nKey::ImportLibrary => "Importar biblioteca",
        I18nKey::ImportLibrarySuccess => {
            "Importación finalizada: {} id de literatura reutilizados, {} nuevos tras conflicto; {} adjuntos ({} renombrados al copiar, {} por plantilla); {} autores reutilizados; {} etiquetas. Ejecute la búsqueda de duplicados si hace falta."
        }
        I18nKey::ImportLibraryFailed => "Error al importar la biblioteca: {}",
        I18nKey::ImportLibrarySelectPackage => {
            "Seleccionar un paquete de exportación o su carpeta superior"
        }
        I18nKey::SelectNewFile => "Seleccionar nuevo archivo",
        I18nKey::Confirm => "Aceptar",
        I18nKey::LoadingMetadata => "Obteniendo metadatos...",
        I18nKey::FetchFailed => "Error al obtener",
        I18nKey::Retry => "Reintentar",
        I18nKey::Close => "Cerrar",
        I18nKey::ConfirmFetch => "Obtener ahora",
        I18nKey::FetchFromSource => "Obtener de {}",
        I18nKey::FetchPlaceholderDoi => "Introducir DOI",
        I18nKey::FetchPlaceholderArxiv => "Introducir ID de arXiv",
        I18nKey::FetchPlaceholderBibtex => "Pegar BibTeX",
        I18nKey::FetchPlaceholderDblp => "Buscar en DBLP",
        I18nKey::FetchPlaceholderOpenAlex => "Buscar en OpenAlex",
        I18nKey::NoContentOrInvalidFormat => "Contenido vacío o formato no válido",
        I18nKey::ImportFailed => "Error de importación",

        I18nKey::LiteratureEditor => "Editor de literatura",
        I18nKey::AuthorPlaceholder => "Autores (separados por comas)",
        I18nKey::JournalPlaceholder => "Revista / Conferencia / Libro",
        I18nKey::Month => "Mes",
        I18nKey::Day => "Día",
        I18nKey::Publisher => "Editorial",
        I18nKey::LocalData => "Datos locales",
        I18nKey::RemoteData => "Datos remotos",
        I18nKey::SubscriptionEditor => "Editor de suscripciones",
        I18nKey::FeedName => "Nombre",
        I18nKey::FeedUrl => "URL",
        I18nKey::UpdateInterval => "Intervalo de actualización",
        I18nKey::SubscriptionNamePlaceholder => "Nombre",
        I18nKey::SubscriptionUrlPlaceholder => "URL RSS",
        I18nKey::UpdateIntervalPlaceholder => "Intervalo (horas)",
        I18nKey::Add => "Añadir",

        I18nKey::SelectedSubscriptionCount => "{} suscripciones seleccionadas",
        I18nKey::AddToLibrary => "+ Añadir a la biblioteca",
        I18nKey::NoSubscriptionSelected => "Ninguna suscripción seleccionada",
        I18nKey::NoAbstract => "No hay resumen disponible",

        I18nKey::CopyCitationTitle => "Copiar cita",
        I18nKey::Style => "Estilo",
        I18nKey::Preview => "Vista previa",
        I18nKey::NoLiteratureSelectedForCitation => "Ninguna literatura seleccionada",
        I18nKey::CitationError => "Error al generar cita",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "Copiado al portapapeles",
        I18nKey::CitationSettings => "Configuración de citas",
        I18nKey::AbbreviateJournalInCitation => "Abreviar el nombre de la revista en las citas",

        I18nKey::Type => "Tipo",
        I18nKey::TypeArticle => "Artículo de revista",
        I18nKey::TypeBook => "Libro",
        I18nKey::TypeConference => "Artículo de conferencia",
        I18nKey::TypeThesis => "Tesis",
        I18nKey::TypePreprint => "Preimpresión",
        I18nKey::TypeTechnicalReport => "Informe técnico",
        I18nKey::TypeWebpage => "Página web",
        I18nKey::TypeOther => "Otro",
        I18nKey::Title => "Título",
        I18nKey::Authors => "Autores",
        I18nKey::Journal => "Revista",
        I18nKey::Year => "Año",
        I18nKey::Volume => "Vol.",
        I18nKey::Issue => "No.",
        I18nKey::Pages => "Pages",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::Abstract => "Resumen",
        I18nKey::Notes => "Notas",
        I18nKey::Attachments => "Adjuntos",
        I18nKey::Folders => "Carpetas",
        I18nKey::NoLiteratureSelected => "No hay literatura seleccionada",
        I18nKey::SelectedCount => "{} artículos seleccionados",
        I18nKey::MainFile => "Archivo principal",
        I18nKey::Attachment => "Adjunto",
        I18nKey::SetAsMainFile => "Establecer como principal",
        I18nKey::SetAsAttachment => "Establecer como adjunto",
        I18nKey::Expand => "Expandir todo ↓",
        I18nKey::Collapse => "Contraer ↑",
        I18nKey::Publication => "Publicación",
        I18nKey::PublicationAbbreviation => "Abreviatura de la revista",
        I18nKey::RelatedLiterature => "Literatura relacionada",
        I18nKey::AddCitation => "Agregar cita",
        I18nKey::References => "Referencias",
        I18nKey::CitedBy => "Citado por",
        I18nKey::Settings => "Configuración",
        I18nKey::Language => "Idioma",
        I18nKey::Appearance => "Apariencia",
        I18nKey::UiScale => "Escala de UI",
        I18nKey::LogLevel => "Log Level",
        I18nKey::NotificationLevel => "Nivel de notificación",
        I18nKey::ThemeStyle => "Estilo de tema",
        I18nKey::Theme => "Tema",
        I18nKey::Dark => "Oscuro",
        I18nKey::Light => "Claro",
        I18nKey::System => "Sistema",
        I18nKey::General => "General",
        I18nKey::SyncReady => "Listo",
        I18nKey::SyncDisabled => "Desactivado",
        I18nKey::SyncRunning => "Sincronizando…",
        I18nKey::SyncSetupRequired => "Configura el destino de sincronización",
        I18nKey::SyncDetails => "Detalles",
        I18nKey::SyncOperationFailed => {
            "La sincronización falló. Reintenta o consulta los registros."
        }
        I18nKey::SyncTargetChanged => {
            "El destino o los ajustes cambiaron. Guarda y confirma de nuevo."
        }
        I18nKey::SyncLocalChanged => "Los datos locales cambiaron. Revisa y confirma de nuevo.",
        I18nKey::SyncRemoteChanged => {
            "Los datos remotos cambiaron o su versión es incierta. Revísalos."
        }
        I18nKey::SyncUnsupported => {
            "Este servicio no admite esta operación segura. No se escribió ningún dato."
        }
        I18nKey::SyncLocalUnavailable => {
            "El archivo o registro local no está disponible. Revísalo y reintenta."
        }
        I18nKey::SyncRemoteRecordMissing => {
            "Faltan registros esperados en el servidor. Se conservaron los datos locales. Revisa el destino y vuelve a confirmar la dirección si es necesario."
        }
        I18nKey::SyncRemoteMissing => {
            "El archivo remoto no existe. Se conservaron los datos locales."
        }
        I18nKey::SyncConflictChanged => {
            "El registro o conflicto cambió. Revisa el contenido actualizado y confirma de nuevo."
        }
        I18nKey::SyncConflictMissing => "Este conflicto ya no existe. Actualiza el estado.",
        I18nKey::SyncSetupInterrupted => {
            "El cambio de destino se interrumpió o fue reemplazado. Confirma de nuevo."
        }
        I18nKey::SyncSetupComplete => "Destino de sincronización cambiado",
        I18nKey::SyncTestDatabaseFirst => "Primero prueba los ajustes actuales de la base de datos",
        I18nKey::SyncTestWebDavFirst => "Primero prueba los ajustes actuales de WebDAV",
        I18nKey::SyncAuthorizeDriveFirst => "Primero autoriza los ajustes actuales de Google Drive",
        I18nKey::SyncKeepLocal => "Conservar local",
        I18nKey::SyncTakeRemote => "Usar remoto",
        I18nKey::SyncErrorBackend => {
            "El servicio de sincronización está desactivado o no está configurado."
        }
        I18nKey::SyncErrorList => {
            "No se pudo listar los archivos remotos. Revisa la conexión y reintenta."
        }
        I18nKey::SyncErrorTransfer => {
            "La transferencia no se completó. Revisa la conexión o los permisos."
        }
        I18nKey::SyncStageDownload => "Descarga",
        I18nKey::SyncStageUpload => "Carga",
        I18nKey::SyncStageFiles => "Procesamiento de adjuntos",
        I18nKey::SyncStageSetup => "Configuración de conexión",
        I18nKey::SyncErrorNetwork => "Error de conexión o tiempo de espera agotado",
        I18nKey::SyncErrorAuthentication => "Autenticación fallida o acceso denegado",
        I18nKey::SyncErrorPermission => "Sin permiso de escritura",
        I18nKey::SyncErrorDiskFull => "Espacio en disco insuficiente",
        I18nKey::SyncErrorData => "Formato de datos o esquema de base de datos incompatible",
        I18nKey::SyncStateReadFailed => {
            "No se pudo leer el estado de sincronización. Revisa los registros y vuelve a intentarlo."
        }
        I18nKey::SyncNoHistory => "Aún no hay historial de sincronización.",
        I18nKey::SyncErrorSummary => {
            "No se pudo guardar el resultado. Revisa el almacenamiento local."
        }
        I18nKey::SyncConfirmClearLocalDb => {
            "Peligro: vuelve a pulsar en 30 segundos para vaciar la base local"
        }
        I18nKey::SyncConfirmClearLocalFiles => {
            "Peligro: vuelve a pulsar en 30 segundos para borrar los archivos locales"
        }
        I18nKey::SyncConfirmClearRemoteDb => {
            "Peligro: vuelve a pulsar en 30 segundos para vaciar la base remota"
        }
        I18nKey::SyncConfirmClearRemoteFiles => {
            "Peligro: vuelve a pulsar en 30 segundos para borrar los archivos remotos"
        }
        I18nKey::SyncLocalDbCleared => "Base local vaciada",
        I18nKey::SyncLocalFilesTrashed => "Archivos locales movidos a la papelera",
        I18nKey::SyncMaintenanceStarted => "Operación iniciada; consulta los registros: {}",
        I18nKey::SyncLocalCheckComplete => {
            "Verificación completada: {} archivos revisados, {} ausentes"
        }
        I18nKey::SyncRemoteVersion => "Versión remota",
        I18nKey::SyncLocalHash => "Suma de verificación local",
        I18nKey::SyncFieldOther => "Otro campo",
        I18nKey::SyncFieldName => "Nombre",
        I18nKey::SyncFieldRead => "Leído",
        I18nKey::SyncFieldAdded => "Añadido a la biblioteca",
        I18nKey::SyncFieldDeleted => "Eliminado",
        I18nKey::SyncFieldSize => "Tamaño del archivo",
        I18nKey::SyncFieldOrder => "Orden",
        I18nKey::SyncFieldDate => "Fecha",
        I18nKey::SyncFieldInterval => "Intervalo de actualización",
        I18nKey::SyncFieldReference => "Registro relacionado",
        I18nKey::SyncFieldGeometry => "Posición e intervalo",
        I18nKey::SyncFieldColor => "Color",
        I18nKey::SyncFieldRating => "Valoración",
        I18nKey::SyncYes => "Sí",
        I18nKey::SyncNo => "No",
        I18nKey::SyncReadingStatus => "Estado de lectura",
        I18nKey::SyncToRead => "Por leer",
        I18nKey::Sync => "Sincronización",
        I18nKey::About => "Acerca de",
        I18nKey::Cancel => "Cancelar",
        I18nKey::Save => "Guardar",
        I18nKey::LibrarySettings => "Ajustes de la biblioteca",
        I18nKey::AttachmentDir => "Directorio de adjuntos",
        I18nKey::AttachmentDirDesc => "Los PDF y adjuntos se guardarán aquí",
        I18nKey::DatabaseDir => "Directorio de la base de datos",
        I18nKey::DatabaseDirDesc => "Ubicación de los archivos de datos",
        I18nKey::FilenameTemplate => "Formato de nombre de archivo",
        I18nKey::FilenameTemplateDesc => {
            "Custom renaming rules for attachments. Available variables: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}. Supports using '/' for folder hierarchy."
        }
        I18nKey::GeneralOptions => "Opciones generales",
        I18nKey::AboutDesc => "Gestor de literatura de alto rendimiento basado en GPUI.",
        I18nKey::BatchRename => "Batch Rename",
        I18nKey::BatchRenameCompleted => {
            "Cambio de nombre por lotes completado: {} correctos, {} omitidos"
        }
        I18nKey::BatchRenameCompletedWithFailures => {
            "Cambio de nombre por lotes completado: {} correctos, {} omitidos, {} fallidos. {}"
        }
        I18nKey::BatchRenameFailed => "No se puede continuar con el cambio de nombre por lotes: {}",
        I18nKey::BatchRenameSourceNotRegularFile => {
            "El archivo de origen falta o no es un archivo normal: {}"
        }
        I18nKey::BatchRenameSourceNameUnreadable => {
            "No se puede leer el nombre del archivo de origen"
        }
        I18nKey::BatchRenameTargetExists => "El archivo de destino ya existe: {}",
        I18nKey::BatchRenameRenameFailed => "Error al cambiar el nombre del archivo: {}",
        I18nKey::BatchRenameSaveFailed => {
            "Los archivos se renombraron, pero no se guardaron los registros; no se puede continuar: {}"
        }
        I18nKey::CleanupOrphanedFiles => "Cleanup Orphaned Files",
        I18nKey::Copyright => "© 2026 Lumen. Todos los derechos reservados.",
        // Sort
        I18nKey::SortBy => "Ordenar",
        I18nKey::SortByTitle => "Título",
        I18nKey::SortByAuthor => "Autor",
        I18nKey::SortByYear => "Año",
        I18nKey::SortByJournal => "Revista",
        I18nKey::SortByDateAdded => "Fecha de incorporación",
        I18nKey::SortBySubscriptionSource => "Fuente de suscripción",
        I18nKey::SortAscending => "Ascendente",
        I18nKey::SortDescending => "Descendente",

        I18nKey::UpdatedAt => "Actualizado en",

        // Sync
        I18nKey::FileSyncLastRun => "Última sincronización de archivos",
        I18nKey::FileSyncSummaryUnavailable => "Resumen de sincronización no disponible",
        I18nKey::FileSyncNeedsAttention => {
            "La sincronización de archivos requiere atención: conflictos, divergencias u objetos irrecuperables"
        }
        I18nKey::FileSyncWaitingStatus => {
            "Adjuntos en espera: documento abierto, registros pendientes o descargas bajo demanda"
        }
        I18nKey::SyncSkippedBusy => "Ya hay una sincronización en curso, solicitud no iniciada",
        I18nKey::SyncUploaded => "Subidos",
        I18nKey::SyncDownloaded => "Descargados",
        I18nKey::SyncDeleted => "Eliminados",
        I18nKey::SyncFailures => "Fallos",
        I18nKey::SyncWaiting => "En espera",
        I18nKey::SyncPendingDownload => "Descarga pendiente",
        I18nKey::SyncUnknownDivergence => "Divergencias",
        I18nKey::SyncUnrecoverable => "Irrecuperables",
        I18nKey::DatabaseSyncNeedsSetup => "Elegir dirección de sincronización",
        I18nKey::DatabaseSyncSetupDescription => {
            "La copia elegida sustituye todos los datos Lumen del destino, incluidas sus entradas únicas. Se conservan los archivos adjuntos; los archivos que falten siguen la configuración de descarga. Detén la sincronización de los otros dispositivos antes de sustituir la nube y reconéctalos con la copia de la nube. Cancelar conserva los datos."
        }
        I18nKey::DatabaseSyncUseLocal => "Sustituir nube con local",
        I18nKey::DatabaseSyncUseRemote => "Sustituir local con nube",
        I18nKey::DatabaseSyncSetupComplete => "Base sustituida; sincronización reanudada",
        I18nKey::DatabaseSyncConflict => "Hay conflictos de sincronización",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "No se encontraron diferencias de contenido visibles, pero las versiones de sincronización están en conflicto. Elige qué copia conservar."
        }
        I18nKey::DatabaseSyncPartialFailure => "La sincronización falló parcialmente",
        I18nKey::DatabaseSyncPendingCount => "Nuevos cambios pendientes",
        I18nKey::DatabaseSyncPendingLocalChanges => {
            "Nuevos cambios locales durante la sincronización siguen pendientes"
        }
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "Las versiones remotas están por debajo de la línea base de sincronización local (posible reversión del servidor); los datos locales no se sobrescribieron — verifique la copia de seguridad del servidor"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "Regresiones de versión",
        I18nKey::DatabaseSyncError => "Error de sincronización",
        I18nKey::DatabaseSyncUploaded => "Subidos",
        I18nKey::DatabaseSyncDownloaded => "Descargados",
        I18nKey::DatabaseSyncConflictsCount => "Conflictos",
        I18nKey::DatabaseSyncFailuresCount => "Fallos",
        I18nKey::TestConnection => "Probar conexión",
        I18nKey::WebDavSettings => "Ajustes de WebDAV",
        I18nKey::EnableWebDav => "Activar WebDAV",
        I18nKey::DatabaseSettings => "Ajustes de base de datos",
        I18nKey::EndpointUrl => "URL del servidor",
        I18nKey::Username => "Nombre de usuario",
        I18nKey::Password => "Contraseña",
        I18nKey::RemotePath => "Ruta remota",
        I18nKey::Host => "Host",
        I18nKey::Port => "Puerto",
        I18nKey::DatabaseName => "Nombre de la base de datos",
        I18nKey::EnableSSL => "Activar SSL",
        I18nKey::UseRemoteDatabase => "Usar base de datos remota",
        I18nKey::ConnectionSuccess => "Conexión exitosa",
        I18nKey::ConnectionFailed => "Conexión fallida",
        I18nKey::SearchOrCreateTags => "Buscar o crear etiquetas...",
        I18nKey::CreateTag => "Crear etiqueta",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "Configuración del visor PDF",
        I18nKey::PdfViewerSettingsDesc => "Personalizar la aplicación para abrir archivos PDF",
        I18nKey::UseCustomPdfViewer => "Usar visor PDF personalizado",
        I18nKey::PdfViewerPathMacos => "Aplicación macOS",
        I18nKey::PdfViewerPathWindows => "Programa Windows",
        I18nKey::SelectMetadataCandidate => "Seleccione los metadatos más coincidentes",

        I18nKey::NetworkProxySettings => "Network Proxy",
        I18nKey::EnableProxyServer => "Enable Custom Proxy Server",
        I18nKey::ProxyAddress => "Proxy Server Address",
        I18nKey::ProxyDesc => "Supports HTTP, HTTPS or SOCKS5 protocol, e.g. http://127.0.0.1:7890",

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "Archivo no encontrado",
        I18nKey::FileNotFoundMsg => "La ruta {:?} no existe",
        I18nKey::DataConsistentTitle => "Datos consistentes",
        I18nKey::DataConsistentMsg => {
            "Los metadatos obtenidos son idénticos a los datos locales. No es necesario fusionar."
        }
        I18nKey::LiteratureMergedMsg => "\"{}\" se fusionó.",

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "Esta literatura no tiene ID de arXiv ni enlace relacionado. No se pueden obtener metadatos de arXiv."
        }
        I18nKey::FetchFailedDblp => {
            "El título de la literatura está vacío. No se puede buscar en DBLP."
        }
        I18nKey::FetchFailedCrossref => {
            "Esta literatura no tiene campo DOI o está vacío. No se pueden obtener metadatos de Crossref."
        }
        I18nKey::FetchFailedOpenAlex => {
            "Tanto el DOI como el título están vacíos. No se puede buscar en OpenAlex."
        }

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "Actualización masiva de metadatos ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "Configuración de traducción",
        I18nKey::TranslationSettingsDesc => {
            "Configure el motor de traducción y las claves API para el lector PDF."
        }
        I18nKey::TranslationEngine => "Motor de traducción",
        I18nKey::TranslationSettingsTab => "Traducción",
        I18nKey::NoApiKeyRequired => {
            "Este motor no requiere clave API y se puede usar directamente."
        }
        I18nKey::AiBackend => "Backend de IA",
        I18nKey::NiuTransApiKey => "Clave API de NiuTrans",
        I18nKey::GoogleApiKey => "Clave API de Google Cloud",
        I18nKey::BaiduApiKey => "Baidu AppID#Key",
        I18nKey::YoudaoApiKey => "Youdao AppID#Key",
        I18nKey::DeepLApiKey => "Clave API de DeepL",
        I18nKey::AiApiKey => "Clave API de IA",
        I18nKey::AiApiBase => "URL base API",
        I18nKey::AiModel => "Modelo",
        I18nKey::AiTemperature => "Temperatura",
        I18nKey::AiMaxTokens => "Tokens máx.",
        I18nKey::AiContextWindow => "Ventana de contexto",
        I18nKey::AiCompressionStrategy => "Estrategia de compresión",
        I18nKey::SlidingWindow => "Ventana deslizante",
        I18nKey::SummaryCompression => "Resumen",
        I18nKey::AiBackendName => "Nombre",
        I18nKey::AiBackendType => "Tipo",
        I18nKey::AiAddBackend => "Añadir backend",
        I18nKey::AiActive => "Activo",
        I18nKey::AiNoBackends => "No hay backends de IA configurados",
        I18nKey::TargetLanguage => "Idioma de destino",
        I18nKey::EngineGoogleFree => "Google (gratuito)",
        I18nKey::EngineBingFree => "Bing (gratuito)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "NiuTrans",
        I18nKey::EngineBaidu => "Baidu",
        I18nKey::EngineYoudao => "Youdao",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "IA",
        I18nKey::AiBackendsSettingsTab => "Backends IA",
        I18nKey::AiChatSettingsTab => "Chat IA",
        I18nKey::DefaultSystemPrompt => "Prompt del sistema predeterminado",
        I18nKey::BackendSelection => "Selección de backend",
        I18nKey::ActiveBackend => "Backend activo",
        I18nKey::EnableThinking => "Activar razonamiento",
        I18nKey::InternalReaderDesc => {
            "Cuando el lector externo está desactivado, el PDF se abrirá con el lector integrado"
        }
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "Editar notas (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "Marcador sin nombre",
        I18nKey::SelectMacosPdfReader => "Seleccionar lector PDF de macOS",
        I18nKey::SelectWindowsPdfReader => "Seleccionar lector PDF de Windows",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "Introduzca el contenido de la nota...",
        I18nKey::ViewNote => "Ver nota",
        I18nKey::AddNote => "Añadir nota",
        I18nKey::Highlight => "Resaltar",
        I18nKey::Underline => "Subrayar",
        I18nKey::LoadingOutline => "Cargando esquema...",
        I18nKey::NoOutline => "Este documento no tiene esquema",
        I18nKey::RectangleAnnotation => "Rectángulo",
        I18nKey::PageRange => "Página {}-{}",
        I18nKey::SinglePage => "Página {}",
        I18nKey::SelectTextToTranslate => "Seleccione texto para traducir",
        I18nKey::Translate => "Traducir",
        I18nKey::OriginalSection => "Original",
        I18nKey::TranslationSection => "Traducción",
        I18nKey::Translating => "Traduciendo...",
        I18nKey::TranslationPending => "Traducción pendiente",
        I18nKey::NoNotes => "Sin notas",
        I18nKey::CopyAsImage => "Copiar como imagen",
        I18nKey::PdfEngineError => "Error del motor de renderizado PDF",
        I18nKey::TranslationNotImplemented => "Traducción no implementada",
        I18nKey::CreatePip => "Nuevo PiP",
        I18nKey::DeletePage => "Eliminar página",
        I18nKey::SaveAsImage => "Guardar como imagen",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "Chat IA",
        I18nKey::NewChat => "Nuevo chat",
        I18nKey::ChatInputPlaceholder => "Escribe un mensaje...",
        I18nKey::NoChatSessions => "Sin conversaciones",
        I18nKey::DeleteChat => "Eliminar chat",
        I18nKey::SendSelection => "Enviar selección",
        I18nKey::QuoteLabel => "Cita",
        I18nKey::AttachFile => "Adjuntar archivo",
        I18nKey::NoAttachments => "Sin archivos adjuntos",
        I18nKey::AiThinking => "Pensando...",
        I18nKey::BackToSessions => "Volver a sesiones",
        I18nKey::EditSystemPrompt => "Editar prompt del sistema",
        I18nKey::DefaultChatTitle => "Chat",
        I18nKey::ChatSessionDeleted => "Chat eliminado",

        // PDF Search
        I18nKey::SearchInPdf => "Buscar en PDF",
        I18nKey::SearchInputPlaceholder => "Ingrese términos de búsqueda...",
        I18nKey::SyncMetadataTab => "Sincronización de metadatos",
        I18nKey::EnableGoogleDrive => "Activar Google Drive",
        I18nKey::GoogleDriveDesc => "Sincronizar archivos adjuntos a Google Drive",
        I18nKey::ClientId => "ID de cliente",
        I18nKey::ClientSecret => "Secreto de cliente",
        I18nKey::Authorize => "Autorizar",
        I18nKey::DataManagement => "Data Management",
        I18nKey::ClearLocalDb => "Clear Local Database",
        I18nKey::ClearLocalFiles => "Clear Local Files",
        I18nKey::CheckLocalFiles => "Check Local Files",
        I18nKey::ClearCloudDb => "Clear Cloud Database",
        I18nKey::ClearCloudFiles => "Clear Cloud Files",

        I18nKey::AttachmentDownloading => {
            "Descargando el archivo adjunto desde el servidor remoto..."
        }
        I18nKey::AttachmentPendingDownloadNotice => {
            "El adjunto tiene un estado de sincronización bajo demanda pendiente"
        }
        I18nKey::AttachmentUnrecoverableMissingNotice => {
            "El objeto remoto no existe; no se puede recuperar el archivo"
        }
        I18nKey::AttachmentFileConflictNotice => {
            "Archivos local y remoto modificados; sobrescritura automática evitada"
        }
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "Falta línea base confiable o contenidos divergentes; sobrescritura automática evitada"
        }
        I18nKey::AttachmentRestoreFailedNotice => {
            "Error al restaurar el adjunto; verifique la conexión y permisos"
        }
        I18nKey::AttachmentOpenFailedNotice => {
            "No se pudo abrir el adjunto con el programa externo"
        }
    }
}
