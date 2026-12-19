use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::TypeBooklet => "Брошюра",
        I18nKey::TypeInBook => "Часть книги",
        I18nKey::TypeInCollection => "Глава книги",
        I18nKey::TypeManual => "Руководство",
        I18nKey::TypeMastersThesis => "Магистерская диссертация",
        I18nKey::TypePhdThesis => "Докторская диссертация",
        I18nKey::TypeProceedings => "Труды конференции",
        I18nKey::TypeUnpublished => "Неопубликованная работа",
        I18nKey::PublicationJournalName => "Название журнала",
        I18nKey::PublicationConferenceName => "Название конференции",
        I18nKey::PublicationBookName => "Название книги",
        I18nKey::PublicationGenericName => "Название публикации",
        I18nKey::PublicationConferenceAbbreviation => "Сокращение конференции",
        I18nKey::PublicationGenericAbbreviation => "Сокращение публикации",
        I18nKey::ReviewConference => "Конференция",
        I18nKey::ReviewCustomFolder => "Пользовательская папка",
        I18nKey::ReviewCCFRank => "Рейтинг CCF",
        I18nKey::ReviewJCRRank => "Квартиль JCR",
        I18nKey::ReviewCASRank => "Категория CAS",

        I18nKey::ReviewApply => "Применить выбор",
        I18nKey::ReviewSelectSource => "Выберите источник данных",
        I18nKey::ReviewWholeRecord => {
            "Выбор применяется ко всей записи, включая состояние удаления. Другие связанные записи обрабатываются отдельно."
        }
        I18nKey::ReviewWholeFile => {
            "Выбор применяется только к этому вложению. Конфликты базы данных обрабатываются отдельно."
        }
        I18nKey::ReviewInvalidRecord => {
            "Не удалось разобрать запись. Она сохранена. Перезагрузите данные или проверьте журнал."
        }
        I18nKey::ReviewUnavailable => "Отображение пока недоступно",
        I18nKey::ReviewAnnotations => "Аннотации",
        I18nKey::ReviewRecordedFileSize => "Размер в локальной записи",
        I18nKey::ReviewRecordedHash => "Локальный хеш при обнаружении конфликта",
        I18nKey::ReviewSyncItems => "Ожидающие элементы: {}",
        I18nKey::ReviewFilePreviewNote => {
            "Предпросмотр PDF пока недоступен. Неизвестные удалённые имена и размеры не означают отсутствие файла."
        }
        I18nKey::ReviewReferencesReadFailed => {
            "Не удалось прочитать локальные связи. Предыдущее содержимое сохранено. Перезагрузите данные."
        }

        I18nKey::ReviewMergeBusy => {
            "Объединение уже выполняется в фоне. Дождитесь завершения и перезагрузите данные."
        }
        I18nKey::ReviewDuplicate => "Объединение дубликатов",
        I18nKey::ReviewA => "Публикация A",
        I18nKey::ReviewB => "Публикация B",
        I18nKey::ReviewMaster => "Основная запись",
        I18nKey::ReviewUseAsMaster => "Сделать основной",
        I18nKey::ReviewMerge => "Объединить записи",
        I18nKey::ReviewMergePartial => {
            "Некоторые операции могли завершиться. Автоматического отката и повтора нет. Закройте окно, проверьте библиотеку и повторите поиск дубликатов."
        }
        I18nKey::ReviewMergeChanged => {
            "Не удалось проверить записи или выбор вложений. Перезагрузите и проверьте данные перед повторной попыткой. Объединение не начато."
        }
        I18nKey::ReviewReload => "Перезагрузить",
        I18nKey::ReviewMergeFailure => "Объединение не завершено. Этап сбоя:",
        I18nKey::ReviewRelations => "Перенос связанных данных",
        I18nKey::ReviewNoFieldDifferences => {
            "Метаданные совпадают; связанные данные требуют подтверждения"
        }
        I18nKey::ReviewComplexPlaceholder => {
            "Предпросмотр заметок и аннотаций пока недоступен. При объединении действуют существующие правила переноса."
        }
        I18nKey::ReviewMembers => "В группе осталось записей: {}",
        I18nKey::ReviewProcessing => "Обработка",

        I18nKey::ReviewSkip => "Пропустить",
        I18nKey::ReviewFailed => "Ошибка",

        I18nKey::ReviewTitle => "Сравнение публикаций",
        I18nKey::ReviewBack => "К списку",
        I18nKey::ReviewDifferences => "Различающиеся поля",
        I18nKey::ReviewFetched => "Полученные данные",
        I18nKey::ReviewUntitled => "Без названия",
        I18nKey::ReviewEmpty => "Нет",
        I18nKey::ReviewBibtexEditor => "Редакторы",
        I18nKey::ReviewBibtexSource => "Источник BibTeX",
        I18nKey::ReviewOriginalBooktitle => "Исходное название сборника",
        I18nKey::ReviewOrganization => "Организация",
        I18nKey::BibtexChapter => "Глава",
        I18nKey::BibtexSchool => "Учебное заведение",
        I18nKey::BibtexInstitution => "Учреждение",
        I18nKey::BibtexNote => "Примечание BibTeX",
        I18nKey::BibtexMissingFields => "Отсутствуют обязательные поля",
        I18nKey::ReviewOnlyDifferences => "Только различия",
        I18nKey::ReviewMetadata => "Сравнение метаданных",
        I18nKey::ReviewPending => "Ожидает обработки",
        I18nKey::ReviewSaveFailed => {
            "Не удалось сохранить. Выбор сохранён. Проверьте журнал перед повторной попыткой."
        }

        I18nKey::SyncDocumentOpen => {
            "PDF открыт. Обновление отложено; закройте документ и повторите попытку."
        }
        I18nKey::SyncLegacyRecovery => {
            "Сервер старой записи восстановления неизвестен. Файлы сохранены для проверки; перезапись на текущем сервере отключена."
        }
        I18nKey::SyncFileMissing => "Файл вложения отсутствует локально и на сервере",
        I18nKey::SyncFileInvalidMetadata => {
            "Некорректные метаданные вложения или отсутствует родительская публикация"
        }
        I18nKey::SyncFileUnavailable => {
            "Нет доступа к локальному вложению; проверьте права и тип файла"
        }
        I18nKey::SyncLiteratureLabel => "Публикация",
        I18nKey::SyncAttachmentLabel => "Вложение",
        I18nKey::SyncLocalPathLabel => "Локальный путь",
        I18nKey::SyncRemoteTargetLabel => "Удалённое хранилище",
        I18nKey::SyncObjectPathLabel => "Путь объекта",
        I18nKey::SyncRunLabel => "Сеанс синхронизации",
        I18nKey::SyncRecoveryRequired => {
            "Обновление не завершено. Исходный и загруженный файлы сохранены; проверьте папку восстановления."
        }
        I18nKey::SyncRetainedFiles => "Показать сохранённые файлы",
        I18nKey::SyncPdfUpdateWarning => {
            "Разметка облачного PDF может отличаться; аннотации не переносятся автоматически. Открытые документы будут закрыты и открыты снова после успешного обновления."
        }

        I18nKey::SyncRecheckRequired => "Необходимо повторно проверить синхронизацию вложений",
        I18nKey::SyncCancelled => "Ожидание отменено",

        I18nKey::SyncReplaceLocalWithRemote => "Заменить локальные данные удалёнными",
        I18nKey::SyncReplaceRemoteWithLocal => "Заменить удалённые данные локальными",
        I18nKey::SyncConfirmReplacement => "Подтвердить замену данных",
        I18nKey::SyncReplacementSavedTarget => {
            "Используется сохранённое хранилище. Сначала включите и сохраните соответствующие настройки синхронизации."
        }
        I18nKey::SyncSaveBeforeReplacement => {
            "Сохраните и включите настройки синхронизации и дождитесь их применения."
        }
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV синхронизирует только файлы вложений. На новом устройстве сначала подключите базу метаданных или импортируйте резервную копию библиотеки."
        }
        I18nKey::SyncQueued => "Ожидание завершения предыдущей синхронизации",
        I18nKey::SyncCancelWaiting => "Отменить ожидание",
        I18nKey::SyncChooseDirection => "Выбрать направление",

        I18nKey::WebDavSwitchTitle
        | I18nKey::WebDavSwitchDescription
        | I18nKey::WebDavSwitchUseLocal
        | I18nKey::WebDavSwitchUseRemote
        | I18nKey::SyncTargetSwitchInProgress => crate::en_us::translate(key),

        I18nKey::Library => "Библиотека",
        I18nKey::Subscription => "Подписки",

        // Native macOS Menu
        I18nKey::Hide => "Скрыть Lumen",
        I18nKey::HideOthers => "Скрыть остальные",
        I18nKey::ShowAll => "Показать все",
        I18nKey::Services => "Службы",
        I18nKey::AllLiterature => "Вся литература",
        I18nKey::Uncategorized => "Без категории",
        I18nKey::Trash => "Корзина",
        I18nKey::Tags => "Теги",
        I18nKey::AllSubscription => "Все подписки",
        I18nKey::Unread => "Непрочитанные",
        I18nKey::StatusReading => "Читаю",
        I18nKey::StatusRead => "Прочитано",
        I18nKey::FolderNamePlaceholder => "Имя папки",
        I18nKey::TagNamePlaceholder => "Имя тега",
        I18nKey::Version => "Версия",
        I18nKey::EmptyFolder => "Папка пуста",
        I18nKey::NoMatchFound => "Совпадений не найдено",
        I18nKey::SearchBoxPlaceholder => "Поиск по названию, автору или журналу...",
        I18nKey::ManualAdd => "Добавить вручную",
        I18nKey::BibTeXImport => "Импорт BibTeX",
        I18nKey::DoiImport => "Импорт DOI",
        I18nKey::ArXivImport => "Импорт arXiv",
        I18nKey::DblpSearch => "Поиск DBLP",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "Поиск дубликатов",
        I18nKey::NewFolder => "Новая папка",
        I18nKey::ExpandAllFolders => "Развернуть все",
        I18nKey::CollapseAllFolders => "Свернуть все",
        I18nKey::EmptyTrash => "Очистить корзину",
        I18nKey::Rename => "Переименовать",
        I18nKey::Delete => "Удалить",
        I18nKey::NewSubscription => "Новая подписка",
        I18nKey::OpenInBrowser => "Открыть в браузере",
        I18nKey::MarkAsRead => "Отметить как прочитанное",
        I18nKey::MarkAsUnread => "Отметить как непрочитанное",
        I18nKey::UpdateSubscription => "Обновить",
        I18nKey::EditSubscription => "Редактировать подписку",
        I18nKey::Unsubscribe => "Отписаться",
        I18nKey::AddSubscription => "Добавить подписку",
        I18nKey::UpdateAllSubscriptions => "Обновить все подписки",
        I18nKey::SubscriptionUpdated => "Подписка {} обновлена",
        I18nKey::SubscriptionUpdateFailed => "Ошибка обновления подписки {}: {}",
        I18nKey::NewSubFolder => "Создать подпапку",
        I18nKey::Edit => "Редактировать",
        I18nKey::Quit => "Выйти",
        I18nKey::PermanentDelete => "Удалить навсегда",
        I18nKey::CopyCitation => "Копировать цитату",
        I18nKey::FetchFrom => "Получить из...",
        I18nKey::BatchFetchMetadata => "Пакетное обновление метаданных",
        I18nKey::AddTo => "Добавить в...",
        I18nKey::RestoreTo => "Восстановить в...",
        I18nKey::RemoveFromFolder => "Удалить из папки",
        I18nKey::RevealInFinder => "Показать в Finder",
        I18nKey::RevealInExplorer => "Показать в Проводнике",
        I18nKey::OpenPath => "Открыть путь",
        I18nKey::ReplaceFile => "Заменить файл",
        I18nKey::DeleteFile => "Удалить файл",
        I18nKey::Export => "Экспорт",
        I18nKey::ExportAnnotatedPdf => "Экспортировать PDF с аннотациями",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF экспортирован (с аннотациями)",
        I18nKey::ExportAnnotatedPdfFailed => "Не удалось экспортировать PDF с аннотациями",
        I18nKey::ExportAnnotatedPdfNoAnnotations => "В этом документе нет аннотаций для экспорта",
        I18nKey::ExportLibrary => "Экспортировать резервную копию библиотеки",
        I18nKey::ExportLibrarySuccess => {
            "Экспорт завершён: {} публикаций, {} вложений ({} пропущено), {} аннотаций"
        }
        I18nKey::ExportLibraryFailed => "Не удалось экспортировать библиотеку: {}",
        I18nKey::ExportLibrarySelectFolder => "Выберите папку экспорта",
        I18nKey::ImportLibrary => "Импортировать библиотеку",
        I18nKey::ImportLibrarySuccess => {
            "Импорт завершён: id литературы переиспользовано {}, новых после конфликта {}; вложений {} ({} переименовано при копировании, {} по шаблону); авторов переиспользовано {}; меток {}. При необходимости запустите поиск дубликатов."
        }
        I18nKey::ImportLibraryFailed => "Не удалось импортировать библиотеку: {}",
        I18nKey::ImportLibrarySelectPackage => "Выберите пакет экспорта или родительскую папку",
        I18nKey::SelectNewFile => "Выбрать новый файл",
        I18nKey::Confirm => "ОК",
        I18nKey::LoadingMetadata => "Получение метаданных...",
        I18nKey::FetchFailed => "Ошибка получения",
        I18nKey::Retry => "Повторить",
        I18nKey::Close => "Закрыть",
        I18nKey::ConfirmFetch => "Получить",
        I18nKey::FetchFromSource => "Получить из {}",
        I18nKey::FetchPlaceholderDoi => "Введите DOI",
        I18nKey::FetchPlaceholderArxiv => "Введите arXiv ID",
        I18nKey::FetchPlaceholderBibtex => "Вставьте BibTeX",
        I18nKey::FetchPlaceholderDblp => "Поиск в DBLP",
        I18nKey::FetchPlaceholderOpenAlex => "Поиск в OpenAlex",
        I18nKey::NoContentOrInvalidFormat => "Пусто или неверный формат",
        I18nKey::ImportFailed => "Ошибка импорта",

        I18nKey::LiteratureEditor => "Редактор литературы",
        I18nKey::AuthorPlaceholder => "Авторы (через запятую)",
        I18nKey::JournalPlaceholder => "Журнал / Конференция / Книга",
        I18nKey::Month => "Месяц",
        I18nKey::Day => "День",
        I18nKey::Publisher => "Издатель",
        I18nKey::LocalData => "Локальные данные",
        I18nKey::RemoteData => "Удаленные данные",
        I18nKey::SubscriptionEditor => "Редактор подписок",
        I18nKey::FeedName => "Имя",
        I18nKey::FeedUrl => "URL",
        I18nKey::UpdateInterval => "Интервал обновления",
        I18nKey::SubscriptionNamePlaceholder => "Имя",
        I18nKey::SubscriptionUrlPlaceholder => "RSS URL",
        I18nKey::UpdateIntervalPlaceholder => "Интервал (в часах)",
        I18nKey::Add => "Добавить",

        I18nKey::SelectedSubscriptionCount => "Выбрано подписок: {}",
        I18nKey::AddToLibrary => "+ Добавить в библиотеку",
        I18nKey::NoSubscriptionSelected => "Подписка не выбрана",
        I18nKey::NoAbstract => "Нет аннотации",

        I18nKey::CopyCitationTitle => "Копировать цитату",
        I18nKey::Style => "Стиль",
        I18nKey::Preview => "Предпросмотр",
        I18nKey::NoLiteratureSelectedForCitation => "Литература не выбрана",
        I18nKey::CitationError => "Ошибка генерации цитаты",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "Скопировано в буфер обмена",
        I18nKey::CitationSettings => "Настройки цитирования",
        I18nKey::AbbreviateJournalInCitation => "Сокращать название журнала в цитатах",

        I18nKey::Type => "Тип",
        I18nKey::TypeArticle => "Статья",
        I18nKey::TypeBook => "Книга",
        I18nKey::TypeConference => "Материалы конференции",
        I18nKey::TypeThesis => "Диссертация",
        I18nKey::TypePreprint => "Препринт",
        I18nKey::TypeTechnicalReport => "Технический отчет",
        I18nKey::TypeWebpage => "Веб-страница",
        I18nKey::TypeOther => "Другое",
        I18nKey::Title => "Заголовок",
        I18nKey::Authors => "Авторы",
        I18nKey::Journal => "Журнал",
        I18nKey::Year => "Год",
        I18nKey::Volume => "Vol.",
        I18nKey::Issue => "No.",
        I18nKey::Pages => "Pages",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::Abstract => "Аннотация",
        I18nKey::Notes => "Заметки",
        I18nKey::Attachments => "Вложения",
        I18nKey::Folders => "Папки",
        I18nKey::NoLiteratureSelected => "Литература не выбрана",
        I18nKey::SelectedCount => "Выбрано литературы: {}",
        I18nKey::MainFile => "Основной файл",
        I18nKey::Attachment => "Вложение",
        I18nKey::SetAsMainFile => "Сделать основным",
        I18nKey::SetAsAttachment => "Сделать вложением",
        I18nKey::Expand => "Развернуть всё ↓",
        I18nKey::Collapse => "Свернуть ↑",
        I18nKey::Publication => "Публикация",
        I18nKey::PublicationAbbreviation => "Аббревиатура журнала",
        I18nKey::RelatedLiterature => "Связанная литература",
        I18nKey::AddCitation => "Добавить цитату",
        I18nKey::References => "Ссылки",
        I18nKey::CitedBy => "Цитируется",
        I18nKey::Settings => "Настройки",
        I18nKey::Language => "Язык",
        I18nKey::Appearance => "Внешний вид",
        I18nKey::UiScale => "Масштаб интерфейса",
        I18nKey::LogLevel => "Log Level",
        I18nKey::NotificationLevel => "Уровень уведомлений",
        I18nKey::ThemeStyle => "Стиль темы",
        I18nKey::Theme => "Тема",
        I18nKey::Dark => "Темная",
        I18nKey::Light => "Светлая",
        I18nKey::System => "Системная",
        I18nKey::General => "Общие",
        I18nKey::SyncReady => "Готово",
        I18nKey::SyncDisabled => "Отключено",
        I18nKey::SyncRunning => "Синхронизация…",
        I18nKey::SyncSetupRequired => "Настройте место синхронизации",
        I18nKey::SyncDetails => "Подробнее",
        I18nKey::SyncOperationFailed => {
            "Синхронизация не удалась. Повторите попытку или проверьте журнал."
        }
        I18nKey::SyncTargetChanged => {
            "Место синхронизации или настройки изменены. Сохраните и подтвердите снова."
        }
        I18nKey::SyncLocalChanged => "Локальные данные изменены. Проверьте и подтвердите снова.",
        I18nKey::SyncRemoteChanged => {
            "Удалённые данные изменены или версия неизвестна. Проверьте снова."
        }
        I18nKey::SyncUnsupported => {
            "Сервис не поддерживает эту безопасную операцию. Запись не выполнялась."
        }
        I18nKey::SyncLocalUnavailable => {
            "Локальный файл или запись недоступны. Проверьте и повторите попытку."
        }
        I18nKey::SyncRemoteRecordMissing => {
            "Ожидаемые записи отсутствуют на сервере. Локальные данные сохранены. Проверьте место синхронизации и при необходимости подтвердите направление заново."
        }
        I18nKey::SyncRemoteMissing => "Удалённый файл отсутствует. Локальные данные сохранены.",
        I18nKey::SyncConflictChanged => {
            "Запись или конфликт изменились. Проверьте обновлённые данные и подтвердите снова."
        }
        I18nKey::SyncConflictMissing => "Конфликт больше не существует. Обновите состояние.",
        I18nKey::SyncSetupInterrupted => {
            "Смена места синхронизации прервана или заменена новыми настройками. Подтвердите снова."
        }
        I18nKey::SyncSetupComplete => "Место синхронизации изменено",
        I18nKey::SyncTestDatabaseFirst => "Сначала проверьте текущие настройки базы данных",
        I18nKey::SyncTestWebDavFirst => "Сначала проверьте текущие настройки WebDAV",
        I18nKey::SyncAuthorizeDriveFirst => "Сначала авторизуйте текущие настройки Google Drive",
        I18nKey::SyncKeepLocal => "Сохранить локальную версию",
        I18nKey::SyncTakeRemote => "Использовать удалённую версию",
        I18nKey::SyncErrorBackend => "Сервис синхронизации отключён или настройки недоступны.",
        I18nKey::SyncErrorList => {
            "Не удалось получить список файлов. Проверьте подключение и повторите попытку."
        }
        I18nKey::SyncErrorTransfer => {
            "Передача не завершена. Проверьте подключение или разрешения."
        }
        I18nKey::SyncStageDownload => "Скачивание",
        I18nKey::SyncStageUpload => "Загрузка",
        I18nKey::SyncStageFiles => "Обработка вложений",
        I18nKey::SyncStageSetup => "Настройка подключения",
        I18nKey::SyncErrorNetwork => "Ошибка сети или истекло время ожидания",
        I18nKey::SyncErrorAuthentication => "Ошибка аутентификации или отказ в доступе",
        I18nKey::SyncErrorPermission => "Нет разрешения на запись",
        I18nKey::SyncErrorDiskFull => "Недостаточно места на диске",
        I18nKey::SyncErrorData => "Несовместимый формат данных или схема базы",
        I18nKey::SyncStateReadFailed => {
            "Не удалось прочитать состояние синхронизации. Проверьте журнал и повторите попытку."
        }
        I18nKey::SyncNoHistory => "Истории синхронизации пока нет.",
        I18nKey::SyncErrorSummary => {
            "Не удалось сохранить результат. Проверьте локальное хранилище."
        }
        I18nKey::SyncConfirmClearLocalDb => {
            "Опасно: нажмите снова в течение 30 секунд для очистки локальной базы"
        }
        I18nKey::SyncConfirmClearLocalFiles => {
            "Опасно: нажмите снова в течение 30 секунд для удаления локальных файлов"
        }
        I18nKey::SyncConfirmClearRemoteDb => {
            "Опасно: нажмите снова в течение 30 секунд для очистки удалённой базы"
        }
        I18nKey::SyncConfirmClearRemoteFiles => {
            "Опасно: нажмите снова в течение 30 секунд для удаления удалённых файлов"
        }
        I18nKey::SyncLocalDbCleared => "Локальная база очищена",
        I18nKey::SyncLocalFilesTrashed => "Локальные файлы перемещены в корзину",
        I18nKey::SyncMaintenanceStarted => "Операция начата; проверьте журнал: {}",
        I18nKey::SyncLocalCheckComplete => "Проверка завершена: проверено {}, отсутствует {}",
        I18nKey::SyncRemoteVersion => "Удалённая версия",
        I18nKey::SyncLocalHash => "Локальная контрольная сумма",
        I18nKey::SyncFieldOther => "Другое поле",
        I18nKey::SyncFieldName => "Название",
        I18nKey::SyncFieldRead => "Прочитано",
        I18nKey::SyncFieldAdded => "Добавлено в библиотеку",
        I18nKey::SyncFieldDeleted => "Удалено",
        I18nKey::SyncFieldSize => "Размер файла",
        I18nKey::SyncFieldOrder => "Порядок",
        I18nKey::SyncFieldDate => "Дата",
        I18nKey::SyncFieldInterval => "Интервал обновления",
        I18nKey::SyncFieldReference => "Связанная запись",
        I18nKey::SyncFieldGeometry => "Положение и диапазон",
        I18nKey::SyncFieldColor => "Цвет",
        I18nKey::SyncFieldRating => "Оценка",
        I18nKey::SyncYes => "Да",
        I18nKey::SyncNo => "Нет",
        I18nKey::SyncReadingStatus => "Статус чтения",
        I18nKey::SyncToRead => "К прочтению",
        I18nKey::Sync => "Синхронизация",
        I18nKey::About => "О программе",
        I18nKey::Cancel => "Отмена",
        I18nKey::Save => "Сохранить",
        I18nKey::LibrarySettings => "Настройки библиотеки",
        I18nKey::AttachmentDir => "Каталог вложений",
        I18nKey::AttachmentDirDesc => "Все PDF и вложения будут сохранены в этом каталоге",
        I18nKey::DatabaseDir => "Каталог базы данных",
        I18nKey::DatabaseDirDesc => "Где хранятся файлы базы данных",
        I18nKey::FilenameTemplate => "Формат имени файла",
        I18nKey::FilenameTemplateDesc => {
            "Custom renaming rules for attachments. Available variables: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}. Supports using '/' for folder hierarchy."
        }
        I18nKey::GeneralOptions => "Общие параметры",
        I18nKey::AboutDesc => {
            "Высокопроизводительное приложение для управления литературой на базе GPUI. Чистый и мощный опыт чтения и исследований."
        }
        I18nKey::BatchRename => "Batch Rename",
        I18nKey::BatchRenameCompleted => {
            "Пакетное переименование завершено: успешно {}, пропущено {}"
        }
        I18nKey::BatchRenameCompletedWithFailures => {
            "Пакетное переименование завершено: успешно {}, пропущено {}, ошибок {}. {}"
        }
        I18nKey::BatchRenameFailed => "Невозможно продолжить пакетное переименование: {}",
        I18nKey::BatchRenameSourceNotRegularFile => {
            "Исходный файл отсутствует или не является обычным файлом: {}"
        }
        I18nKey::BatchRenameSourceNameUnreadable => "Не удалось прочитать имя исходного файла",
        I18nKey::BatchRenameTargetExists => "Целевой файл уже существует: {}",
        I18nKey::BatchRenameRenameFailed => "Не удалось переименовать файл: {}",
        I18nKey::BatchRenameSaveFailed => {
            "Файлы переименованы, но записи не сохранены; продолжение невозможно: {}"
        }
        I18nKey::CleanupOrphanedFiles => "Cleanup Orphaned Files",
        I18nKey::Copyright => "© 2026 Lumen. Все права защищены.",
        // Sort
        I18nKey::SortBy => "Сортировка",
        I18nKey::SortByTitle => "Название",
        I18nKey::SortByAuthor => "Автор",
        I18nKey::SortByYear => "Год",
        I18nKey::SortByJournal => "Журнал",
        I18nKey::SortByDateAdded => "Дата добавления",
        I18nKey::SortBySubscriptionSource => "Источник подписки",
        I18nKey::SortAscending => "По возрастанию",
        I18nKey::SortDescending => "По убыванию",

        I18nKey::UpdatedAt => "Обновлено",

        // Sync
        I18nKey::FileSyncLastRun => "Последняя синхронизация файлов",
        I18nKey::FileSyncSummaryUnavailable => "Сводка синхронизации файлов недоступна",
        I18nKey::FileSyncNeedsAttention => {
            "Синхронизация файлов требует внимания: конфликты, расхождения или невосстановимые объекты"
        }
        I18nKey::FileSyncWaitingStatus => {
            "Вложения ожидают закрытия документа, обработки записей или загрузки по запросу"
        }
        I18nKey::SyncSkippedBusy => "Синхронизация уже выполняется, этот запрос не запущен",
        I18nKey::SyncUploaded => "Отправлено",
        I18nKey::SyncDownloaded => "Загружено",
        I18nKey::SyncDeleted => "Удалено",
        I18nKey::SyncFailures => "Ошибки",
        I18nKey::SyncWaiting => "Ожидание",
        I18nKey::SyncPendingDownload => "Ожидают загрузки",
        I18nKey::SyncUnknownDivergence => "Расхождения",
        I18nKey::SyncUnrecoverable => "Неустранимые",
        I18nKey::DatabaseSyncNeedsSetup => "Выберите направление синхронизации",
        I18nKey::DatabaseSyncSetupDescription => {
            "Выбранная копия заменит все данные Lumen в месте назначения, включая уникальные записи. Файлы вложений сохраняются; отсутствующие загружаются согласно настройкам. Перед заменой облака остановите синхронизацию на других устройствах, затем подключите их заново с облачной копией. Отмена сохраняет данные."
        }
        I18nKey::DatabaseSyncUseLocal => "Заменить облако локальной копией",
        I18nKey::DatabaseSyncUseRemote => "Заменить локальные данные облаком",
        I18nKey::DatabaseSyncSetupComplete => "База заменена; синхронизация возобновлена",
        I18nKey::DatabaseSyncConflict => "Конфликты синхронизации базы данных",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "Отображаемых различий в содержимом нет, но версии синхронизации конфликтуют. Выберите копию для сохранения."
        }
        I18nKey::DatabaseSyncPartialFailure => "Частичная ошибка синхронизации",
        I18nKey::DatabaseSyncPendingCount => "Новые ожидающие изменения",
        I18nKey::DatabaseSyncPendingLocalChanges => {
            "Новые локальные изменения во время синхронизации ожидают отправки"
        }
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "Версии удалённых данных ниже локальной базовой линии синхронизации (возможен откат сервера); локальные данные не перезаписаны — проверьте резервную копию сервера"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "Регрессии версий",
        I18nKey::DatabaseSyncError => "Ошибка синхронизации базы данных",
        I18nKey::DatabaseSyncUploaded => "Загружено",
        I18nKey::DatabaseSyncDownloaded => "Скачано",
        I18nKey::DatabaseSyncConflictsCount => "Конфликты",
        I18nKey::DatabaseSyncFailuresCount => "Ошибки",
        I18nKey::TestConnection => "Проверить соединение",
        I18nKey::WebDavSettings => "Настройки WebDAV",
        I18nKey::EnableWebDav => "Включить WebDAV",
        I18nKey::DatabaseSettings => "Настройки базы данных",
        I18nKey::EndpointUrl => "Адрес сервера",
        I18nKey::Username => "Имя пользователя",
        I18nKey::Password => "Пароль",
        I18nKey::RemotePath => "Удаленный путь",
        I18nKey::Host => "Хост",
        I18nKey::Port => "Порт",
        I18nKey::DatabaseName => "Имя базы данных",
        I18nKey::EnableSSL => "Включить SSL",
        I18nKey::UseRemoteDatabase => "Использовать удалённую базу данных",
        I18nKey::ConnectionSuccess => "Соединение установлено",
        I18nKey::ConnectionFailed => "Ошибка соединения",
        I18nKey::SearchOrCreateTags => "Найти или создать теги...",
        I18nKey::CreateTag => "Создать тег",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "Настройки PDF просмотрщика",
        I18nKey::PdfViewerSettingsDesc => "Настройте приложение для открытия PDF файлов",
        I18nKey::UseCustomPdfViewer => "Использовать собственный PDF просмотрщик",
        I18nKey::PdfViewerPathMacos => "Приложение macOS",
        I18nKey::PdfViewerPathWindows => "Программа Windows",
        I18nKey::SelectMetadataCandidate => "Выберите наиболее подходящие метаданные",

        // Network Proxy
        I18nKey::NetworkProxySettings => "Сетевой прокси",
        I18nKey::EnableProxyServer => "Включить собственный прокси-сервер",
        I18nKey::ProxyAddress => "Адрес прокси-сервера",
        I18nKey::ProxyDesc => {
            "Поддерживает протоколы HTTP, HTTPS или SOCKS5 (например, http://127.0.0.1:7890)"
        }

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "Файл не найден",
        I18nKey::FileNotFoundMsg => "Путь {:?} не существует",
        I18nKey::DataConsistentTitle => "Данные совпадают",
        I18nKey::DataConsistentMsg => {
            "Полученные метаданные полностью совпадают с локальными данными. Слияние не требуется."
        }
        I18nKey::LiteratureMergedMsg => "Запись \"{}\" объединена.",

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "У этой литературы нет arXiv ID или связанной ссылки. Невозможно получить метаданные с arXiv."
        }
        I18nKey::FetchFailedDblp => "Название литературы пусто. Невозможно выполнить поиск в DBLP.",
        I18nKey::FetchFailedCrossref => {
            "У этой литературы нет DOI или поле пусто. Невозможно получить метаданные с Crossref."
        }
        I18nKey::FetchFailedOpenAlex => {
            "DOI и название пусты. Невозможно выполнить поиск в OpenAlex."
        }

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "Пакетное обновление метаданных ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "Настройки перевода",
        I18nKey::TranslationSettingsDesc => {
            "Настройте движок перевода и API-ключи для PDF-читателя."
        }
        I18nKey::TranslationEngine => "Движок перевода",
        I18nKey::TranslationSettingsTab => "Перевод",
        I18nKey::NoApiKeyRequired => {
            "Этот движок не требует API-ключа и может использоваться напрямую."
        }
        I18nKey::AiBackend => "ИИ-бэкенд",
        I18nKey::NiuTransApiKey => "NiuTrans API Key",
        I18nKey::GoogleApiKey => "Google Cloud API Key",
        I18nKey::BaiduApiKey => "Baidu AppID#Key",
        I18nKey::YoudaoApiKey => "Youdao AppID#Key",
        I18nKey::DeepLApiKey => "DeepL API Key",
        I18nKey::AiApiKey => "AI API Key",
        I18nKey::AiApiBase => "API Base URL",
        I18nKey::AiModel => "Модель",
        I18nKey::AiTemperature => "Температура",
        I18nKey::AiMaxTokens => "Макс. токенов",
        I18nKey::AiContextWindow => "Контекстное окно",
        I18nKey::AiCompressionStrategy => "Стратегия сжатия",
        I18nKey::SlidingWindow => "Скользящее окно",
        I18nKey::SummaryCompression => "Сводка",
        I18nKey::AiBackendName => "Имя",
        I18nKey::AiBackendType => "Тип",
        I18nKey::AiAddBackend => "Добавить бэкенд",
        I18nKey::AiActive => "Активный",
        I18nKey::AiNoBackends => "AI бэкенды не настроены",
        I18nKey::TargetLanguage => "Язык перевода",
        I18nKey::EngineGoogleFree => "Google (бесплатно)",
        I18nKey::EngineBingFree => "Bing (бесплатно)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "NiuTrans",
        I18nKey::EngineBaidu => "Baidu",
        I18nKey::EngineYoudao => "Youdao",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "AI",
        I18nKey::AiBackendsSettingsTab => "AI бэкенды",
        I18nKey::AiChatSettingsTab => "AI чат",
        I18nKey::DefaultSystemPrompt => "Системный промпт по умолчанию",
        I18nKey::BackendSelection => "Выбор бэкенда",
        I18nKey::ActiveBackend => "Текущий бэкенд",
        I18nKey::EnableThinking => "Включить размышления",
        I18nKey::InternalReaderDesc => {
            "Когда внешний читатель отключён, PDF будет открываться во встроенном читателе"
        }
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "Редактировать заметки (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "Закладка без названия",
        I18nKey::SelectMacosPdfReader => "Выберите программу просмотра PDF для macOS",
        I18nKey::SelectWindowsPdfReader => "Выберите программу просмотра PDF для Windows",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "Введите текст заметки...",
        I18nKey::ViewNote => "Просмотр заметки",
        I18nKey::AddNote => "Добавить заметку",
        I18nKey::Highlight => "Выделение",
        I18nKey::Underline => "Подчёркивание",
        I18nKey::LoadingOutline => "Загрузка оглавления...",
        I18nKey::NoOutline => "У этого документа нет оглавления",
        I18nKey::RectangleAnnotation => "Прямоугольник",
        I18nKey::PageRange => "Стр. {}-{}",
        I18nKey::SinglePage => "Стр. {}",
        I18nKey::SelectTextToTranslate => "Выберите текст для перевода",
        I18nKey::Translate => "Перевести",
        I18nKey::OriginalSection => "Оригинал",
        I18nKey::TranslationSection => "Перевод",
        I18nKey::Translating => "Перевод...",
        I18nKey::TranslationPending => "Перевод ожидает",
        I18nKey::NoNotes => "Нет заметок",
        I18nKey::CopyAsImage => "Копировать как изображение",
        I18nKey::PdfEngineError => "Ошибка движка рендеринга PDF",
        I18nKey::TranslationNotImplemented => "Перевод не реализован",
        I18nKey::CreatePip => "Новая PiP",
        I18nKey::DeletePage => "Удалить страницу",
        I18nKey::SaveAsImage => "Сохранить как изображение",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "AI чат",
        I18nKey::NewChat => "Новый чат",
        I18nKey::ChatInputPlaceholder => "Введите сообщение...",
        I18nKey::NoChatSessions => "Нет чатов",
        I18nKey::DeleteChat => "Удалить чат",
        I18nKey::SendSelection => "Отправить выделенное",
        I18nKey::QuoteLabel => "Цитата",
        I18nKey::AttachFile => "Прикрепить файл",
        I18nKey::NoAttachments => "Нет вложений",
        I18nKey::AiThinking => "Думаю...",
        I18nKey::BackToSessions => "Назад к списку",
        I18nKey::EditSystemPrompt => "Редактировать системный промпт",
        I18nKey::DefaultChatTitle => "Чат",
        I18nKey::ChatSessionDeleted => "Чат удалён",

        // PDF Search
        I18nKey::SearchInPdf => "Поиск в PDF",
        I18nKey::SearchInputPlaceholder => "Введите поисковый запрос...",
        I18nKey::SyncMetadataTab => "Синхронизация метаданных",
        I18nKey::EnableGoogleDrive => "Включить Google Drive",
        I18nKey::GoogleDriveDesc => "Синхронизация вложений с Google Drive",
        I18nKey::ClientId => "ID клиента",
        I18nKey::ClientSecret => "Секрет клиента",
        I18nKey::Authorize => "Авторизовать",
        I18nKey::DataManagement => "Data Management",
        I18nKey::ClearLocalDb => "Clear Local Database",
        I18nKey::ClearLocalFiles => "Clear Local Files",
        I18nKey::CheckLocalFiles => "Check Local Files",
        I18nKey::ClearCloudDb => "Clear Cloud Database",
        I18nKey::ClearCloudFiles => "Clear Cloud Files",

        I18nKey::AttachmentDownloading => "Загрузка файла вложения из удалённого хранилища...",
        I18nKey::AttachmentPendingDownloadNotice => {
            "Для вложения ожидает обработки состояние синхронизации по запросу"
        }
        I18nKey::AttachmentUnrecoverableMissingNotice => {
            "Удалённый объект не существует; файл восстановить невозможно"
        }
        I18nKey::AttachmentFileConflictNotice => {
            "Файлы локально и удалённо изменены; автоматическая перезапись предотвращена"
        }
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "Отсутствует надёжная базовая линия или данные расходятся; перезапись предотвращена"
        }
        I18nKey::AttachmentRestoreFailedNotice => {
            "Не удалось восстановить вложение; проверьте подключение и права доступа"
        }
        I18nKey::AttachmentOpenFailedNotice => "Не удалось открыть вложение во внешней программе",
    }
}
