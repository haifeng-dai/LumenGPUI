use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::Library => "ライブラリ",
        I18nKey::Subscription => "購読",

        // Native macOS Menu
        I18nKey::Hide => "Lumenを隠す",
        I18nKey::HideOthers => "ほかを隠す",
        I18nKey::ShowAll => "すべてを表示",
        I18nKey::Services => "サービス",
        I18nKey::AllLiterature => "すべての文献",
        I18nKey::Uncategorized => "未分類",
        I18nKey::Trash => "ゴミ箱",
        I18nKey::Tags => "タグ",
        I18nKey::AllSubscription => "すべての購読",
        I18nKey::Unread => "未読",
        I18nKey::StatusReading => "読書中",
        I18nKey::StatusRead => "既読",
        I18nKey::FolderNamePlaceholder => "フォルダ名",
        I18nKey::TagNamePlaceholder => "タグ名",
        I18nKey::Version => "バージョン",
        I18nKey::EmptyFolder => "このフォルダは空です",
        I18nKey::NoMatchFound => "一致する文献が見つかりません",
        I18nKey::SearchBoxPlaceholder => "文献、著者、または雑誌を検索...",
        I18nKey::ManualAdd => "手動で追加",
        I18nKey::BibTeXImport => "BibTeX インポート",
        I18nKey::DoiImport => "DOI インポート",
        I18nKey::ArXivImport => "ArXiv インポート",
        I18nKey::DblpSearch => "DBLP 検索",
        I18nKey::DuplicateGroups => "Duplicate Groups",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "重複文献を検索",
        I18nKey::NewFolder => "新しいフォルダ",
        I18nKey::EmptyTrash => "ゴミ箱を空にする",
        I18nKey::Rename => "名前を変更",
        I18nKey::Delete => "削除",
        I18nKey::NewSubscription => "新規購読",
        I18nKey::OpenInBrowser => "ブラウザで開く",
        I18nKey::MarkAsRead => "既读にする",
        I18nKey::MarkAsUnread => "未读にする",
        I18nKey::UpdateSubscription => "更新",
        I18nKey::EditSubscription => "購読を編集",
        I18nKey::Unsubscribe => "購読を解除",
        I18nKey::AddSubscription => "購読を追加",
        I18nKey::UpdateAllSubscriptions => "すべての購読を更新",
        I18nKey::SubscriptionUpdated => "購読 {} を更新しました",
        I18nKey::SubscriptionUpdateFailed => "購読 {} の更新に失敗: {}",
        I18nKey::NewSubFolder => "サブフォルダを作成",
        I18nKey::Edit => "編集",
        I18nKey::Quit => "終了",
        I18nKey::PermanentDelete => "永久に削除",
        I18nKey::CopyCitation => "引用をコピー",
        I18nKey::FetchFrom => "取得元...",
        I18nKey::BatchFetchMetadata => "メタデータを一括更新",
        I18nKey::AddTo => "追加先...",
        I18nKey::RestoreTo => "復元先...",
        I18nKey::RemoveFromFolder => "フォルダから削除",
        I18nKey::RevealInFinder => "Finderで表示",
        I18nKey::RevealInExplorer => "エクスプローラーで表示",
        I18nKey::OpenPath => "パスを開く",
        I18nKey::ReplaceFile => "ファイルを置換",
        I18nKey::DeleteFile => "ファイルを削除",
        I18nKey::Export => "書き出し",
        I18nKey::ExportAnnotatedPdf => "注釈付き PDF を書き出し",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF を書き出しました（注釈付き）",
        I18nKey::ExportAnnotatedPdfFailed => "注釈付き PDF の書き出しに失敗しました",
        I18nKey::ExportAnnotatedPdfNoAnnotations => "この文書に書き出し対象の注釈がありません",
        I18nKey::ExportLibrary => "文献ライブラリのバックアップを書き出し",
        I18nKey::ExportLibrarySuccess => "書き出し完了：文献 {}、添付 {}（スキップ {}）、注釈 {}",
        I18nKey::ExportLibraryFailed => "ライブラリの書き出しに失敗しました：{}",
        I18nKey::ExportLibrarySelectFolder => "書き出し先フォルダを選択",
        I18nKey::ImportLibrary => "文献ライブラリをインポート",
        I18nKey::ImportLibrarySuccess => {
            "インポート完了：文献 ID 再利用 {} / 衝突で新規 {}、添付 {}（コピー時改名 {}、テンプレート {}）、著者再利用 {}、タグ再利用 {}。重複は「重複検出」で確認してください。"
        }
        I18nKey::ImportLibraryFailed => "ライブラリのインポートに失敗しました：{}",
        I18nKey::ImportLibrarySelectPackage => "書き出しパッケージまたは親フォルダを選択",
        I18nKey::SelectNewFile => "新しいファイルを選択",
        I18nKey::Confirm => "OK",
        I18nKey::LoadingMetadata => "リモートソースからメタデータを取得中...",
        I18nKey::FetchFailed => "取得失敗",
        I18nKey::Retry => "再試行",
        I18nKey::Close => "閉じる",
        I18nKey::ConfirmFetch => "取得",
        I18nKey::FetchFromSource => "{} から取得",
        I18nKey::FetchPlaceholderDoi => "DOIを入力してください",
        I18nKey::FetchPlaceholderArxiv => "ArXiv IDを入力してください",
        I18nKey::FetchPlaceholderBibtex => "BibTeXを貼り付けてください",
        I18nKey::FetchPlaceholderDblp => "DBLPで検索",
        I18nKey::FetchPlaceholderOpenAlex => "OpenAlexで検索",
        I18nKey::NoContentOrInvalidFormat => "内容が空または形式が無効です",
        I18nKey::ImportFailed => "インポート失敗",

        I18nKey::LiteratureEditor => "文献エディタ",
        I18nKey::AuthorPlaceholder => "著者 (カンマ区切り)",
        I18nKey::JournalPlaceholder => "雑誌/会議/書名",
        I18nKey::Month => "月",
        I18nKey::Day => "日",
        I18nKey::Publisher => "出版社",
        I18nKey::Field => "項目",
        I18nKey::LocalData => "ローカルデータ",
        I18nKey::RemoteData => "リモートデータ",
        I18nKey::SubscriptionEditor => "購読エディタ",
        I18nKey::FeedName => "名前",
        I18nKey::FeedUrl => "URL",
        I18nKey::UpdateInterval => "更新間隔",
        I18nKey::SubscriptionNamePlaceholder => "名前",
        I18nKey::SubscriptionUrlPlaceholder => "RSS URL",
        I18nKey::UpdateIntervalPlaceholder => "更新間隔 (時間)",
        I18nKey::Add => "追加",

        I18nKey::SelectedSubscriptionCount => "{} 件の購読を選択中",
        I18nKey::AddToLibrary => "+ ライブラリに追加",
        I18nKey::NoSubscriptionSelected => "購読が選択されていません",
        I18nKey::NoAbstract => "抄録なし",

        I18nKey::CopyCitationTitle => "引用をコピー",
        I18nKey::Style => "スタイル",
        I18nKey::Preview => "プレビュー",
        I18nKey::NoLiteratureSelectedForCitation => "文献が選択されていません",
        I18nKey::CitationError => "引用の生成に失敗しました",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "クリップボードにコピーしました",
        I18nKey::CitationSettings => "引用設定",
        I18nKey::AbbreviateJournalInCitation => "引用時にジャーナル名を省略する",

        I18nKey::Type => "タイプ",
        I18nKey::TypeArticle => "論文",
        I18nKey::TypeBook => "書籍",
        I18nKey::TypeConference => "会議論文",
        I18nKey::TypeThesis => "学位論文",
        I18nKey::TypePreprint => "プレプリント",
        I18nKey::TypeTechnicalReport => "技術報告書",
        I18nKey::TypeWebpage => "ウェブページ",
        I18nKey::TypeOther => "その他",
        I18nKey::Title => "タイトル",
        I18nKey::Authors => "著者",
        I18nKey::Journal => "雑誌",
        I18nKey::Year => "年",
        I18nKey::Volume => "Vol.",
        I18nKey::Issue => "No.",
        I18nKey::Pages => "Pages",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::ArXiv => "ArXiv",
        I18nKey::Abstract => "抄録",
        I18nKey::Notes => "ノート",
        I18nKey::Attachments => "添付ファイル",
        I18nKey::Folders => "フォルダ",
        I18nKey::NoLiteratureSelected => "文献が選択されていません",
        I18nKey::SelectedCount => "{} 件の文献を選択中",
        I18nKey::MainFile => "メインファイル",
        I18nKey::Attachment => "添付ファイル",
        I18nKey::SetAsMainFile => "メインファイルに設定",
        I18nKey::SetAsAttachment => "添付ファイルに設定",
        I18nKey::Expand => "すべて展開 ↓",
        I18nKey::Collapse => "折りたたむ ↑",
        I18nKey::Publication => "出版",
        I18nKey::PublicationAbbreviation => "ジャーナル略称",
        I18nKey::RelatedLiterature => "関連文献",
        I18nKey::AddCitation => "引用を追加",
        I18nKey::References => "参考文献",
        I18nKey::CitedBy => "被引用",
        I18nKey::Settings => "設定",
        I18nKey::Language => "言語",
        I18nKey::Appearance => "外観",
        I18nKey::UiScale => "UI スケール",
        I18nKey::LogLevel => "ログレベル",
        I18nKey::NotificationLevel => "通知レベル",
        I18nKey::ThemeStyle => "テーマスタイル",
        I18nKey::Theme => "テーマ",
        I18nKey::Dark => "ダーク",
        I18nKey::Light => "ライト",
        I18nKey::System => "システム",
        I18nKey::General => "全般",
        I18nKey::Sync => "クラウド同期",
        I18nKey::About => "このアプリについて",
        I18nKey::Cancel => "キャンセル",
        I18nKey::Save => "保存",
        I18nKey::LibrarySettings => "ライブラリ設定",
        I18nKey::AttachmentDir => "添付ファイル保存先",
        I18nKey::AttachmentDirDesc => {
            "すべてのPDFおよび添付ファイルはこのディレクトリに保存されます"
        }
        I18nKey::DatabaseDir => "データベースディレクトリ",
        I18nKey::DatabaseDirDesc => "データベースファイルの保存場所",
        I18nKey::FilenameTemplate => "ファイル名形式",
        I18nKey::FilenameTemplateDesc => {
            "添付ファイルの自動リネームルールをカスタマイズします。使用可能な変数: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}。'/' を使用してフォルダ階層を作成できます。"
        }
        I18nKey::GeneralOptions => "全般オプション",
        I18nKey::CloudSyncDesc => {
            "クラウド同期機能は開発中です。将来的にWebDAV、S3、およびマルチデバイス同期をサポートする予定です。"
        }
        I18nKey::AboutDesc => {
            "GPUIで構築された高性能な文献管理アプリ。シンプルでスムーズ、かつ強力な学術読解と研究体験に焦点を当てています。"
        }
        I18nKey::BatchRename => "一括リネーム",
        I18nKey::BatchRenameCompleted => "一括リネーム完了：成功 {}、スキップ {}",
        I18nKey::BatchRenameCompletedWithFailures => {
            "一括リネーム完了：成功 {}、スキップ {}、失敗 {}。{}"
        }
        I18nKey::BatchRenameFailed => "一括リネームを続行できません：{}",
        I18nKey::BatchRenameSourceNotRegularFile => {
            "ソースファイルが存在しないか通常ファイルではありません：{}"
        }
        I18nKey::BatchRenameSourceNameUnreadable => "ソースファイル名を読み取れません",
        I18nKey::BatchRenameTargetExists => "対象ファイルは既に存在します：{}",
        I18nKey::BatchRenameRenameFailed => "ファイルのリネームに失敗しました：{}",
        I18nKey::BatchRenameSaveFailed => {
            "ファイルはリネームされましたが記録を保存できないため続行できません：{}"
        }
        I18nKey::CleanupOrphanedFiles => "孤立ファイルのクリーンアップ",
        I18nKey::Copyright => "© 2026 Lumen. 無断複写・転載を禁じます。",
        // Sort
        I18nKey::SortBy => "並び替え",
        I18nKey::SortByTitle => "タイトル",
        I18nKey::SortByAuthor => "著者",
        I18nKey::SortByYear => "年",
        I18nKey::SortByJournal => "ジャーナル",
        I18nKey::SortAscending => "昇順",
        I18nKey::SortDescending => "降順",

        I18nKey::UpdatedAt => "更新日時",

        // Sync
        I18nKey::SyncMetadata => "メタデータを同期",
        I18nKey::SyncAttachments => "添付ファイルを同期",
        I18nKey::FileSyncLastRun => "最終ファイル同期",
        I18nKey::FileSyncSummaryUnavailable => "ファイル同期サマリーを取得できません",
        I18nKey::FileSyncNeedsAttention => {
            "ファイル同期に要対応：競合・分岐・復元不能なオブジェクトがあります"
        }
        I18nKey::FileSyncWaitingStatus => {
            "ファイル同期待機中：データベース確認またはオンデマンドダウンロードが未完了"
        }
        I18nKey::SyncSkippedBusy => "同期が実行中のため、今回の要求は開始されませんでした",
        I18nKey::SyncUploaded => "アップロード",
        I18nKey::SyncDownloaded => "ダウンロード",
        I18nKey::SyncDeleted => "削除",
        I18nKey::SyncFailures => "失敗",
        I18nKey::SyncWaiting => "待機",
        I18nKey::SyncPendingDownload => "ダウンロード待ち",
        I18nKey::SyncUnknownDivergence => "不一致",
        I18nKey::SyncUnrecoverable => "復元不可",
        I18nKey::DatabaseSyncInProgress => {
            "データベース同期をアップグレード中です。ファイル同期は利用できます"
        }
        I18nKey::DatabaseSyncNeedsInitialization => "データベース同期の初期化が必要です",
        I18nKey::DatabaseSyncNeedsAdoption => "リモートデータベースの採用が必要です",
        I18nKey::DatabaseSyncRemoteAdoptionBlocked => {
            "ローカル資料庫にデータがあるため、別のリモート資料庫は採用できません"
        }
        I18nKey::DatabaseSyncIdentityMismatch => "データベースの識別子が一致しません",
        I18nKey::DatabaseSyncConflict => "データベース同期に競合があります",
        I18nKey::DatabaseSyncPartialFailure => "データベース同期が一部失敗しました",
        I18nKey::DatabaseSyncPendingCount => "同期待ちの新しい変更",
        I18nKey::DatabaseSyncPendingLocalChanges => {
            "同期中に新しいローカル変更が発生し、まだ同期待ちです"
        }
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "リモートデータのバージョンがローカル同期ベースラインを下回っています（サーバーロールバックの可能性）。ローカルデータは上書きされていません。サーバーのバックアップを確認してください"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "バージョンの後退",
        I18nKey::DatabaseSyncError => "データベース同期エラー",
        I18nKey::DatabaseSyncUploaded => "アップロード済み",
        I18nKey::DatabaseSyncDownloaded => "ダウンロード済み",
        I18nKey::DatabaseSyncConflictsCount => "競合",
        I18nKey::DatabaseSyncFailuresCount => "失敗",
        I18nKey::TestConnection => "接続テスト",
        I18nKey::WebDavSettings => "WebDAV 設定",
        I18nKey::EnableWebDav => "WebDAV を有効にする",
        I18nKey::DatabaseSettings => "データベース設定",
        I18nKey::EndpointUrl => "サーバーアドレス",
        I18nKey::Username => "ユーザー名",
        I18nKey::Password => "パスワード",
        I18nKey::RemotePath => "リモートパス",
        I18nKey::Host => "ホスト",
        I18nKey::Port => "ポート",
        I18nKey::DatabaseName => "データベース名",
        I18nKey::EnableSSL => "SSL を有効にする",
        I18nKey::UseRemoteDatabase => "リモートデータベースを使用",
        I18nKey::ConnectionSuccess => "接続成功",
        I18nKey::ConnectionFailed => "接続失敗",
        I18nKey::SearchOrCreateTags => "タグを検索または作成...",
        I18nKey::CreateTag => "\"{}\" を作成",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "PDF ビューア設定",
        I18nKey::PdfViewerSettingsDesc => "PDF ファイルを開くアプリケーションをカスタマイズ",
        I18nKey::UseCustomPdfViewer => "カスタム PDF ビューアを使用",
        I18nKey::PdfViewerPathMacos => "macOS アプリケーション",
        I18nKey::PdfViewerPathWindows => "Windows プログラム",
        I18nKey::SelectMetadataCandidate => "最適なメタデータ候補を選択",

        // Network Proxy
        I18nKey::NetworkProxySettings => "ネットワークプロキシ",
        I18nKey::EnableProxyServer => "カスタムプロキシサーバーを有効にする",
        I18nKey::ProxyAddress => "プロキシサーバーアドレス",
        I18nKey::ProxyDesc => {
            "HTTP、HTTPS、または SOCKS5 プロトコルをサポート（例：http://127.0.0.1:7890）"
        }

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "ファイルが見つかりません",
        I18nKey::FileNotFoundMsg => "パス {:?} は存在しません",
        I18nKey::DataConsistentTitle => "データは一致しています",
        I18nKey::DataConsistentMsg => {
            "取得したメタデータはローカルデータと完全に一致しています。マージは不要です。"
        }
        I18nKey::LiteratureMergedTitle => "文献がマージされました",
        I18nKey::LiteratureMergedMsg => {
            "「{}」の複製は主文献と同一であり、自動的にゴミ箱に移動されました。"
        }

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "この文献に ArXiv ID または関連リンクがありません。ArXiv からメタデータを取得できません。"
        }
        I18nKey::FetchFailedDblp => "文献のタイトルが空です。DBLP で検索できません。",
        I18nKey::FetchFailedCrossref => {
            "この文献に DOI フィールドがないか、空です。Crossref からメタデータを取得できません。"
        }
        I18nKey::FetchFailedOpenAlex => "DOI とタイトルの両方が空です。OpenAlex で検索できません。",

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "メタデータを一括更新中 ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "翻訳設定",
        I18nKey::TranslationSettingsDesc => "PDF リーダーの翻訳エンジンと API キーを設定します。",
        I18nKey::TranslationEngine => "翻訳エンジン",
        I18nKey::TranslationSettingsTab => "翻訳",
        I18nKey::NoApiKeyRequired => {
            "このエンジンは API キー不要です。そのままご利用いただけます。"
        }
        I18nKey::AiBackend => "AI バックエンド",
        I18nKey::NiuTransApiKey => "NiuTrans API Key",
        I18nKey::GoogleApiKey => "Google Cloud API Key",
        I18nKey::BaiduApiKey => "Baidu AppID#Key",
        I18nKey::YoudaoApiKey => "Youdao AppID#Key",
        I18nKey::DeepLApiKey => "DeepL API Key",
        I18nKey::AiApiKey => "AI API Key",
        I18nKey::AiApiBase => "API Base URL",
        I18nKey::AiModel => "モデル",
        I18nKey::AiContextWindow => "コンテキストウィンドウ",
        I18nKey::AiCompressionStrategy => "圧縮戦略",
        I18nKey::SlidingWindow => "スライディングウィンドウ",
        I18nKey::SummaryCompression => "要約圧縮",
        I18nKey::AiBackendName => "名前",
        I18nKey::AiBackendType => "タイプ",
        I18nKey::AiAddBackend => "バックエンドを追加",
        I18nKey::AiActive => "アクティブ",
        I18nKey::AiNoBackends => "AI バックエンドが設定されていません",
        I18nKey::TargetLanguage => "翻訳先言語",
        I18nKey::EngineGoogleFree => "Google (無料)",
        I18nKey::EngineBingFree => "Bing (無料)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "NiuTrans",
        I18nKey::EngineBaidu => "Baidu",
        I18nKey::EngineYoudao => "Youdao",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "AI",
        I18nKey::AiBackendsSettingsTab => "AI バックエンド",
        I18nKey::AiChatSettingsTab => "AI チャット",
        I18nKey::DefaultSystemPrompt => "デフォルトシステムプロンプト",
        I18nKey::BackendSelection => "バックエンド選択",
        I18nKey::ActiveBackend => "現在のバックエンド",
        I18nKey::EnableThinking => "思考プロセスを有効にする",
        I18nKey::InternalReaderDesc => "外部リーダーを無効にすると、PDF は内蔵リーダーで開かれます",
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "メモを編集 (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "無名ブックマーク",
        I18nKey::SelectMacosPdfReader => "macOS PDF ビューアを選択",
        I18nKey::SelectWindowsPdfReader => "Windows PDF ビューアを選択",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "メモを入力...",
        I18nKey::ViewNote => "メモを見る",
        I18nKey::AddNote => "メモを追加",
        I18nKey::Highlight => "ハイライト",
        I18nKey::Underline => "下線",
        I18nKey::LoadingOutline => "目次を読み込み中...",
        I18nKey::NoOutline => "この文書に目次はありません",
        I18nKey::RectangleAnnotation => "矩形",
        I18nKey::PageRange => "{}–{} ページ",
        I18nKey::SinglePage => "{} ページ",
        I18nKey::SelectTextToTranslate => "テキストを選択して翻訳",
        I18nKey::Translate => "翻訳",
        I18nKey::OriginalSection => "原文",
        I18nKey::TranslationSection => "翻訳",
        I18nKey::Translating => "翻訳中...",
        I18nKey::TranslationPending => "翻訳待機中",
        I18nKey::NoNotes => "メモはありません",
        I18nKey::CopyAsImage => "画像としてコピー",
        I18nKey::PdfEngineError => "PDF レンダリングエンジンエラー",
        I18nKey::CloseWindow => "ウィンドウを閉じる",
        I18nKey::TranslationNotImplemented => "翻訳機能は未実装です",
        I18nKey::CreatePip => "新規PiP",
        I18nKey::DeletePage => "ページを削除",
        I18nKey::SaveAsImage => "画像として保存",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "AI チャット",
        I18nKey::NewChat => "新しいチャット",
        I18nKey::ChatInputPlaceholder => "メッセージを入力...",
        I18nKey::NoChatSessions => "チャットがありません",
        I18nKey::DeleteChat => "チャットを削除",
        I18nKey::SendSelection => "選択範囲を送信",
        I18nKey::QuoteLabel => "引用",
        I18nKey::AttachFile => "ファイルを添付",
        I18nKey::NoAttachments => "添付ファイルなし",
        I18nKey::AiThinking => "考え中...",
        I18nKey::BackToSessions => "セッション一覧に戻る",
        I18nKey::EditSystemPrompt => "システムプロンプトを編集",
        I18nKey::DefaultChatTitle => "チャット",
        I18nKey::ChatSessionDeleted => "チャットを削除しました",

        // PDF Search
        I18nKey::SearchInPdf => "PDF を検索",
        I18nKey::SearchInputPlaceholder => "検索キーワードを入力...",
        I18nKey::SyncMetadataTab => "メタデータ同期",
        I18nKey::SyncAttachmentTab => "添付ファイル同期",
        I18nKey::EnableGoogleDrive => "Google Drive を有効にする",
        I18nKey::GoogleDriveDesc => "添付ファイルを Google Drive に同期",
        I18nKey::ClientId => "クライアント ID",
        I18nKey::ClientSecret => "クライアントシークレット",
        I18nKey::Authorize => "認証",
        I18nKey::DataManagement => "Data Management",
        I18nKey::ClearLocalDb => "Clear Local Database",
        I18nKey::ClearLocalFiles => "Clear Local Files",
        I18nKey::CheckLocalFiles => "Check Local Files",
        I18nKey::ClearCloudDb => "Clear Cloud Database",
        I18nKey::ClearCloudFiles => "Clear Cloud Files",
        I18nKey::PurgeSyncedDeletions => "削除済みデータを整理",
        I18nKey::PurgeDeletedData => "削除済みデータを完全に整理（ローカル + リモート）",
        I18nKey::PurgeDeletedDataUnsupported => {
            "削除済みデータの安全な整理は現在サポートされていません。デバイスの水位と保持期間プロトコルがなく、続行するとオフラインデバイスの増分同期が壊れます"
        }

        // File Library Sync Dialog
        I18nKey::FileLibraryInitRequiredTitle => "リモートファイルストレージの初期化",
        I18nKey::FileLibraryInitRequiredDesc => {
            "リモートストレージが空で未初期化です。現在のローカルライブラリの添付ファイル保存先として初期化しますか？"
        }
        I18nKey::FileLibraryInitializing => "リモートファイルストレージを初期化中...",
        I18nKey::FileLibraryInitSuccess => "リモートファイルストレージの初期化に成功しました",
        I18nKey::FileLibraryInitFailed => "リモートファイルストレージの初期化に失敗しました",
        I18nKey::FileLibraryUnidentified => {
            "リモートストレージに識別不能なファイルが存在します。安全のため同期できません"
        }
        I18nKey::FileLibraryIdentityMismatch => {
            "リモートファイルストレージのライブラリ ID がローカルと一致しません。同期を拒否しました"
        }

        // Attachment Instant Restore & Conflict Notifications
        I18nKey::AttachmentRestoring => "リモートから添付ファイルを復元中...",
        I18nKey::AttachmentPendingDownloadNotice => {
            "オンデマンドダウンロード待ちです。即時復元を試行しています"
        }
        I18nKey::AttachmentUnrecoverableMissingNotice => {
            "リモートオブジェクトが存在しないため、ファイルを復元できません"
        }
        I18nKey::AttachmentFileConflictNotice => {
            "ローカルとリモートの両方でファイルが変更されたため、自動上書きを防止しました"
        }
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "信頼できるベースラインがないか内容が分岐しているため、自動上書きを防止しました"
        }
        I18nKey::AttachmentRestoreFailedNotice => {
            "添付ファイルの復元に失敗しました。接続や権限を確認してください"
        }
        I18nKey::AttachmentOpenFailedNotice => "外部プログラムで添付ファイルを開けませんでした",
    }
}
