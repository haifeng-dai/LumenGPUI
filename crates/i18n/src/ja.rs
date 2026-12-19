use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::TypeBooklet => "小冊子",
        I18nKey::TypeInBook => "書籍の一部",
        I18nKey::TypeInCollection => "書籍の章",
        I18nKey::TypeManual => "マニュアル",
        I18nKey::TypeMastersThesis => "修士論文",
        I18nKey::TypePhdThesis => "博士論文",
        I18nKey::TypeProceedings => "会議録",
        I18nKey::TypeUnpublished => "未出版作品",
        I18nKey::PublicationJournalName => "雑誌名",
        I18nKey::PublicationConferenceName => "会議名",
        I18nKey::PublicationBookName => "収録書名",
        I18nKey::PublicationGenericName => "出版物名",
        I18nKey::PublicationConferenceAbbreviation => "会議略称",
        I18nKey::PublicationGenericAbbreviation => "出版物略称",
        I18nKey::ReviewConference => "会議",
        I18nKey::ReviewCustomFolder => "カスタムフォルダー",
        I18nKey::ReviewCCFRank => "CCF ランク",
        I18nKey::ReviewJCRRank => "JCR 四分位",
        I18nKey::ReviewCASRank => "CAS 区分",

        I18nKey::ReviewApply => "選択を適用",
        I18nKey::ReviewSelectSource => "採用するデータを選択してください",
        I18nKey::ReviewWholeRecord => {
            "この選択は削除状態を含む記録全体に適用されます。他の関連記録は別途処理します。"
        }
        I18nKey::ReviewWholeFile => {
            "この選択はこの添付ファイルのみに適用されます。データベースの競合は別途処理します。"
        }
        I18nKey::ReviewInvalidRecord => {
            "記録を解析できません。元の記録は保持されています。再読み込みするかログを確認してください。"
        }
        I18nKey::ReviewUnavailable => "まだ表示できません",
        I18nKey::ReviewAnnotations => "注釈",
        I18nKey::ReviewRecordedFileSize => "ローカル記録のサイズ",
        I18nKey::ReviewRecordedHash => "競合検出時のローカルハッシュ",
        I18nKey::ReviewSyncItems => "未処理の項目：{}",
        I18nKey::ReviewFilePreviewNote => {
            "PDF プレビューは未対応です。リモートの名前やサイズが不明でも、ファイルの欠落を意味しません。"
        }
        I18nKey::ReviewReferencesReadFailed => {
            "ローカルの関連情報を読み取れません。以前の内容は保持されています。再読み込みしてください。"
        }

        I18nKey::ReviewMergeBusy => {
            "別の文献統合がバックグラウンドで実行中です。完了後に再読み込みしてください。"
        }
        I18nKey::ReviewDuplicate => "重複文献の統合",
        I18nKey::ReviewA => "文献 A",
        I18nKey::ReviewB => "文献 B",
        I18nKey::ReviewMaster => "主文献",
        I18nKey::ReviewUseAsMaster => "主文献にする",
        I18nKey::ReviewMerge => "選択した文献を統合",
        I18nKey::ReviewMergePartial => {
            "一部の操作は完了している可能性があります。自動で元に戻したり再試行したりしません。画面を閉じてライブラリを確認し、再度重複を検索してください。"
        }
        I18nKey::ReviewMergeChanged => {
            "文献または添付ファイルの選択を確認できません。再読み込みして確認してください。統合はまだ開始されていません。"
        }
        I18nKey::ReviewReload => "再読み込み",
        I18nKey::ReviewMergeFailure => "統合未完了。失敗した段階：",
        I18nKey::ReviewRelations => "関連データの移行",
        I18nKey::ReviewNoFieldDifferences => {
            "メタデータは一致していますが、関連内容の確認が必要です"
        }
        I18nKey::ReviewComplexPlaceholder => {
            "ノートと注釈のプレビューは未対応です。統合時は既存の移行規則に従います。"
        }
        I18nKey::ReviewMembers => "このグループの残り：{} 件",
        I18nKey::ReviewProcessing => "処理中",

        I18nKey::ReviewSkip => "この項目をスキップ",
        I18nKey::ReviewFailed => "処理失敗",

        I18nKey::ReviewTitle => "文献の比較と処理",
        I18nKey::ReviewBack => "一覧に戻る",
        I18nKey::ReviewDifferences => "異なる項目",
        I18nKey::ReviewFetched => "取得したデータ",
        I18nKey::ReviewUntitled => "無題",
        I18nKey::ReviewEmpty => "なし",
        I18nKey::ReviewBibtexEditor => "編者",
        I18nKey::ReviewBibtexSource => "BibTeX ソース",
        I18nKey::ReviewOriginalBooktitle => "元の会議録タイトル",
        I18nKey::ReviewOrganization => "団体",
        I18nKey::BibtexChapter => "章",
        I18nKey::BibtexSchool => "学校",
        I18nKey::BibtexInstitution => "機関",
        I18nKey::BibtexNote => "BibTeX 注記",
        I18nKey::BibtexMissingFields => "必須項目が不足しています",
        I18nKey::ReviewOnlyDifferences => "相違点のみ",
        I18nKey::ReviewMetadata => "メタデータ比較",
        I18nKey::ReviewPending => "未処理",
        I18nKey::ReviewSaveFailed => {
            "保存できませんでした。選択は保持されています。ログを確認して再試行してください。"
        }

        I18nKey::SyncDocumentOpen => {
            "PDF を閲覧中のため更新を保留しました。閉じてから再試行してください。"
        }
        I18nKey::SyncLegacyRecovery => {
            "旧復旧記録のサーバーを特定できません。確認用にファイルを保持しており、現在のサーバーへの上書きは無効です。"
        }
        I18nKey::SyncFileMissing => "添付ファイルがローカルとサーバーの両方にありません",
        I18nKey::SyncFileInvalidMetadata => "添付メタデータが無効か、親文献がありません",
        I18nKey::SyncFileUnavailable => {
            "添付のローカルパスにアクセスできません。権限とファイル形式を確認してください"
        }
        I18nKey::SyncLiteratureLabel => "文献",
        I18nKey::SyncAttachmentLabel => "添付",
        I18nKey::SyncLocalPathLabel => "ローカルパス",
        I18nKey::SyncRemoteTargetLabel => "同期先",
        I18nKey::SyncObjectPathLabel => "オブジェクトパス",
        I18nKey::SyncRunLabel => "同期実行",
        I18nKey::SyncRecoveryRequired => {
            "ファイル更新が未完了です。元ファイルとダウンロードは保持されています。復旧フォルダーを確認してください。"
        }
        I18nKey::SyncRetainedFiles => "保持したファイルを表示",
        I18nKey::SyncPdfUpdateWarning => {
            "クラウド PDF はレイアウトが異なる場合があります。注釈は自動移行されません。開いている文書は閉じられ、更新成功後に再度開きます。"
        }

        I18nKey::SyncRecheckRequired => "添付ファイルの同期状態を再確認してください",
        I18nKey::SyncCancelled => "待機をキャンセルしました",

        I18nKey::SyncReplaceLocalWithRemote => "リモートでローカルを置換",
        I18nKey::SyncReplaceRemoteWithLocal => "ローカルでリモートを置換",
        I18nKey::SyncConfirmReplacement => "同期の置換を確認",
        I18nKey::SyncReplacementSavedTarget => {
            "保存済みの同期先を使用します。先に該当する設定を有効にして保存してください。"
        }
        I18nKey::SyncSaveBeforeReplacement => {
            "同期設定を保存して有効にし、適用されるまでお待ちください。"
        }
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV は添付ファイルのみ同期します。新しい端末では、先にメタデータベースに接続するか文献庫のバックアップをインポートしてください。"
        }
        I18nKey::SyncQueued => "先行する同期処理の完了を待機中",
        I18nKey::SyncCancelWaiting => "待機をキャンセル",
        I18nKey::SyncChooseDirection => "同期方向を選択",

        I18nKey::WebDavSwitchTitle
        | I18nKey::WebDavSwitchDescription
        | I18nKey::WebDavSwitchUseLocal
        | I18nKey::WebDavSwitchUseRemote
        | I18nKey::SyncTargetSwitchInProgress => crate::en_us::translate(key),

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
        I18nKey::ArXivImport => "arXiv インポート",
        I18nKey::DblpSearch => "DBLP 検索",
        I18nKey::SyncConflicts => "Version Conflicts",
        I18nKey::NoDuplicatesFound => "No duplicates found",
        I18nKey::DuplicateSearch => "重複文献を検索",
        I18nKey::NewFolder => "新しいフォルダ",
        I18nKey::ExpandAllFolders => "すべて展開",
        I18nKey::CollapseAllFolders => "すべて折りたたむ",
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
        I18nKey::FetchPlaceholderArxiv => "arXiv IDを入力してください",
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
        I18nKey::SyncReady => "準備完了",
        I18nKey::SyncDisabled => "無効",
        I18nKey::SyncRunning => "同期中…",
        I18nKey::SyncSetupRequired => "同期先の設定が必要です",
        I18nKey::SyncDetails => "詳細",
        I18nKey::SyncOperationFailed => "同期に失敗しました。再試行するかログを確認してください。",
        I18nKey::SyncTargetChanged => {
            "同期先または設定が変更されました。保存して再確認してください。"
        }
        I18nKey::SyncLocalChanged => "ローカルデータが変更されました。再確認してください。",
        I18nKey::SyncRemoteChanged => {
            "リモートデータが変更されたか、バージョンが不明です。再確認してください。"
        }
        I18nKey::SyncUnsupported => {
            "このバックエンドは安全な操作に対応していません。書き込みは行われませんでした。"
        }
        I18nKey::SyncLocalUnavailable => {
            "ローカルファイルまたはレコードを利用できません。確認して再試行してください。"
        }
        I18nKey::SyncRemoteRecordMissing => {
            "リモートに必要なレコードがありません。ローカルデータは保持されています。同期先を確認し、必要に応じて同期方向を再確認してください。"
        }
        I18nKey::SyncRemoteMissing => {
            "リモートファイルがありません。既存のローカルデータは保持されています。"
        }
        I18nKey::SyncConflictChanged => {
            "レコードまたは競合が変更されました。更新後の内容を確認して再度選択してください。"
        }
        I18nKey::SyncConflictMissing => "競合レコードは存在しません。状態を更新してください。",
        I18nKey::SyncSetupInterrupted => {
            "同期先の切り替えが中断されたか、新しい設定に置き換わりました。再確認してください。"
        }
        I18nKey::SyncSetupComplete => "同期先の切り替えが完了しました",
        I18nKey::SyncTestDatabaseFirst => "先に現在のデータベース設定をテストしてください",
        I18nKey::SyncTestWebDavFirst => "先に現在の WebDAV 設定をテストしてください",
        I18nKey::SyncAuthorizeDriveFirst => "先に現在の Google Drive 設定を認証してください",
        I18nKey::SyncKeepLocal => "ローカルを使用",
        I18nKey::SyncTakeRemote => "リモートを使用",
        I18nKey::SyncErrorBackend => "同期バックエンドが無効か、設定を利用できません。",
        I18nKey::SyncErrorList => {
            "リモートファイル一覧を取得できません。接続を確認して再試行してください。"
        }
        I18nKey::SyncErrorTransfer => {
            "ファイル転送が完了しませんでした。接続と権限を確認して再試行してください。"
        }
        I18nKey::SyncStageDownload => "ダウンロード",
        I18nKey::SyncStageUpload => "アップロード",
        I18nKey::SyncStageFiles => "添付ファイルの処理",
        I18nKey::SyncStageSetup => "接続設定",
        I18nKey::SyncErrorNetwork => "ネットワーク接続失敗またはタイムアウト",
        I18nKey::SyncErrorAuthentication => "認証失敗またはアクセス拒否",
        I18nKey::SyncErrorPermission => "書き込み権限がありません",
        I18nKey::SyncErrorDiskFull => "ディスク容量が不足しています",
        I18nKey::SyncErrorData => "データ形式またはデータベース構造が非互換です",
        I18nKey::SyncStateReadFailed => {
            "同期状態を読み取れません。ログを確認して再試行してください。"
        }
        I18nKey::SyncNoHistory => "同期履歴はまだありません。",
        I18nKey::SyncErrorSummary => {
            "同期結果を保存できません。ローカルストレージを確認してください。"
        }
        I18nKey::SyncConfirmClearLocalDb => {
            "危険な操作：30 秒以内に再クリックしてローカルデータベースの消去を確認してください"
        }
        I18nKey::SyncConfirmClearLocalFiles => {
            "危険な操作：30 秒以内に再クリックしてローカルファイルの消去を確認してください"
        }
        I18nKey::SyncConfirmClearRemoteDb => {
            "危険な操作：30 秒以内に再クリックしてリモートデータベースの消去を確認してください"
        }
        I18nKey::SyncConfirmClearRemoteFiles => {
            "危険な操作：30 秒以内に再クリックしてリモートファイルの消去を確認してください"
        }
        I18nKey::SyncLocalDbCleared => "ローカルデータベースを消去しました",
        I18nKey::SyncLocalFilesTrashed => "ローカルファイルをゴミ箱に移動しました",
        I18nKey::SyncMaintenanceStarted => "操作を開始しました。ログを確認してください：{}",
        I18nKey::SyncLocalCheckComplete => "ローカルファイルの確認完了：確認済み {} 件、不足 {} 件",
        I18nKey::SyncRemoteVersion => "リモートバージョン",
        I18nKey::SyncLocalHash => "ローカルチェックサム",
        I18nKey::SyncFieldOther => "その他の項目",
        I18nKey::SyncFieldName => "名前",
        I18nKey::SyncFieldRead => "既読",
        I18nKey::SyncFieldAdded => "ライブラリに追加済み",
        I18nKey::SyncFieldDeleted => "削除済み",
        I18nKey::SyncFieldSize => "ファイルサイズ",
        I18nKey::SyncFieldOrder => "並び順",
        I18nKey::SyncFieldDate => "日付",
        I18nKey::SyncFieldInterval => "更新間隔",
        I18nKey::SyncFieldReference => "関連レコード",
        I18nKey::SyncFieldGeometry => "位置と範囲",
        I18nKey::SyncFieldColor => "色",
        I18nKey::SyncFieldRating => "評価",
        I18nKey::SyncYes => "はい",
        I18nKey::SyncNo => "いいえ",
        I18nKey::SyncReadingStatus => "読書状態",
        I18nKey::SyncToRead => "未読リスト",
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
        I18nKey::SortByDateAdded => "追加日",
        I18nKey::SortBySubscriptionSource => "購読元",
        I18nKey::SortAscending => "昇順",
        I18nKey::SortDescending => "降順",

        I18nKey::UpdatedAt => "更新日時",

        // Sync
        I18nKey::FileSyncLastRun => "最終ファイル同期",
        I18nKey::FileSyncSummaryUnavailable => "ファイル同期サマリーを取得できません",
        I18nKey::FileSyncNeedsAttention => {
            "ファイル同期に要対応：競合・分岐・復元不能なオブジェクトがあります"
        }
        I18nKey::FileSyncWaitingStatus => {
            "添付ファイルは閲覧中の文書、保留レコード、またはオンデマンド取得を待機中です"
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
        I18nKey::DatabaseSyncNeedsSetup => "データベース同期の方向を選択",
        I18nKey::DatabaseSyncSetupDescription => {
            "選択したコピーで宛先のすべての Lumen データを置き換えます。宛先だけにあるレコードも削除されます。添付ファイルは保持され、不足分はダウンロード設定に従います。クラウドを置き換える前に他の端末の同期を停止し、完了後はクラウドのコピーで再接続してください。キャンセルしてもデータは変更されません。"
        }
        I18nKey::DatabaseSyncUseLocal => "ローカルでクラウドを置換",
        I18nKey::DatabaseSyncUseRemote => "クラウドでローカルを置換",
        I18nKey::DatabaseSyncSetupComplete => "置換が完了し、同期を再開しました",
        I18nKey::DatabaseSyncConflict => "データベース同期に競合があります",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "表示できる内容の差分はありませんが、同期バージョンが競合しています。保持するデータを選択してください。"
        }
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
        I18nKey::CreateTag => "タグを作成",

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
        I18nKey::LiteratureMergedMsg => "「{}」を統合しました。",

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => {
            "この文献に arXiv ID または関連リンクがありません。arXiv からメタデータを取得できません。"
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
        I18nKey::AiTemperature => "温度",
        I18nKey::AiMaxTokens => "最大トークン数",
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

        I18nKey::AttachmentDownloading => "リモートから添付ファイルをダウンロード中...",
        I18nKey::AttachmentPendingDownloadNotice => {
            "添付ファイルに未処理のオンデマンド同期状態があります"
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
