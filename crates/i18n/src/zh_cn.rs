use crate::I18nKey;

pub fn translate(key: I18nKey) -> &'static str {
    match key {
        I18nKey::ReviewConference => "会议",
        I18nKey::ReviewCustomFolder => "自定义文件夹",
        I18nKey::ReviewCCFRank => "CCF 分级",
        I18nKey::ReviewJCRRank => "JCR 分区",
        I18nKey::ReviewCASRank => "中科院分区",

        I18nKey::ReviewApply => "应用选择",
        I18nKey::ReviewSelectSource => "请选择要采用的来源",
        I18nKey::ReviewWholeRecord => {
            "当前选择适用于整条记录，包括删除状态；不同时处理其他关联记录。"
        }
        I18nKey::ReviewWholeFile => "当前选择仅用于此附件，不同时处理数据库冲突。",
        I18nKey::ReviewInvalidRecord => "记录内容无法解析，已保留原记录。请重新加载或查看日志。",
        I18nKey::ReviewUnavailable => "暂不可展示",
        I18nKey::ReviewAnnotations => "批注",
        I18nKey::ReviewRecordedFileSize => "本地记录大小",
        I18nKey::ReviewRecordedHash => "冲突时本地哈希",
        I18nKey::ReviewSyncItems => "待处理事项：{}",
        I18nKey::ReviewFilePreviewNote => {
            "PDF 预览尚未实现；未取得的远端名称和大小不表示文件缺失。"
        }
        I18nKey::ReviewReferencesReadFailed => "无法读取本地关联信息，已保留先前内容。请重新加载。",

        I18nKey::ReviewMergeBusy => "已有文献合并正在后台执行，请等待完成后重新加载。",
        I18nKey::ReviewMergeAcknowledged => "我已确认上述合并及删除操作",
        I18nKey::ReviewDuplicate => "重复文献合并",
        I18nKey::ReviewA => "文献 A",
        I18nKey::ReviewB => "文献 B",
        I18nKey::ReviewMaster => "主文献",
        I18nKey::ReviewUseAsMaster => "设为主文献",
        I18nKey::ReviewMerge => "合并所选文献",
        I18nKey::ReviewConfirmMerge => "确认合并",
        I18nKey::ReviewMergeEffects => {
            "标签、文件夹、引用、笔记及批注将迁移到主文献；评分和阅读状态沿用现有合并规则。副本文献将移入回收站，未勾选的附件将被删除。"
        }
        I18nKey::ReviewMergeOmitted => "以下未勾选附件将移入系统回收站并删除附件记录：",
        I18nKey::ReviewMergeKeepAll => "已选择保留全部附件",
        I18nKey::ReviewMergePartial => {
            "部分操作可能已完成，不会自动回滚或重试。请关闭界面检查资料库，再重新查重。"
        }
        I18nKey::ReviewMergeChanged => {
            "无法确认当前文献或附件选择，请重新加载并检查后再次确认。尚未开始合并。"
        }
        I18nKey::ReviewReload => "重新加载",
        I18nKey::ReviewMergeFailure => "合并未完成，失败阶段：",
        I18nKey::ReviewRelations => "关联数据迁移",
        I18nKey::ReviewNoFieldDifferences => "元数据一致，关联内容仍需确认",
        I18nKey::ReviewComplexPlaceholder => "笔记与批注预览尚未实现，合并时按现有规则迁移。",
        I18nKey::ReviewMembers => "本组剩余 {} 篇文献",
        I18nKey::ReviewProcessing => "正在处理",

        I18nKey::ReviewSkip => "跳过此项",
        I18nKey::ReviewFailed => "处理失败",

        I18nKey::ReviewTitle => "文献对比与处理",
        I18nKey::ReviewBack => "返回列表",
        I18nKey::ReviewDifferences => "差异字段",
        I18nKey::ReviewFetched => "获取的数据",
        I18nKey::ReviewUntitled => "无标题",
        I18nKey::ReviewEmpty => "无",
        I18nKey::ReviewOnlyDifferences => "只显示差异",
        I18nKey::ReviewPreviewUnavailable => "预览尚未实现",
        I18nKey::ReviewMetadata => "元数据对比",
        I18nKey::ReviewPending => "待处理",
        I18nKey::ReviewComplete => "本次对比已处理完成",
        I18nKey::ReviewSaveFailed => "保存失败，当前选择已保留，请检查日志后重试",

        I18nKey::SyncDocumentOpen => "PDF 正在阅读，更新已延后；关闭文档后重试",
        I18nKey::SyncLegacyRecovery => {
            "旧恢复记录无法确认所属服务器，文件已保留；请查看保留文件，不会对当前服务器执行覆盖。"
        }
        I18nKey::SyncFileMissing => "附件文件缺失：本地与远端均不存在",
        I18nKey::SyncFileInvalidMetadata => "附件元数据无效或所属文献不存在",
        I18nKey::SyncFileUnavailable => "无法访问附件本地路径，请检查权限及文件类型",
        I18nKey::SyncLiteratureLabel => "文献",
        I18nKey::SyncAttachmentLabel => "附件",
        I18nKey::SyncLocalPathLabel => "本地路径",
        I18nKey::SyncRemoteTargetLabel => "远端目标",
        I18nKey::SyncObjectPathLabel => "对象路径",
        I18nKey::SyncAttentionBreakdown => {
            "待处理项：数据库冲突 {database} · 附件冲突 {files} · 附件缺失 {missing}"
        }
        I18nKey::SyncAttentionCountNote => {
            "附件缺失数量来自最近一次同步检查；合计为事项数，并非去重后的文献数。"
        }
        I18nKey::SyncRunLabel => "同步标识",
        I18nKey::SyncRecoveryRequired => "文件更新未完成，原文件和下载结果已保留，请检查恢复目录",
        I18nKey::SyncRetainedFiles => "查看保留文件",
        I18nKey::SyncPdfUpdateWarning => {
            "采用云端 PDF 可能改变页面布局，现有批注不会自动迁移。正在阅读的文档将关闭，更新成功后重新打开。"
        }

        I18nKey::SyncRecheckRequired => "需要重新检查附件同步状态",
        I18nKey::SyncCancelled => "已取消等待",

        I18nKey::SyncReplaceLocalWithRemote => "用远程替换本地",
        I18nKey::SyncReplaceRemoteWithLocal => "用本地替换远程",
        I18nKey::SyncConfirmReplacement => "确认同步替换操作",
        I18nKey::SyncReplacementSavedTarget => {
            "使用已保存的同步目标。请先启用并保存对应设置，再执行替换。"
        }
        I18nKey::SyncSaveBeforeReplacement => "请先保存并启用对应同步设置，等待配置应用完成。",
        I18nKey::WebDavAttachmentsOnly => {
            "WebDAV 仅同步附件文件。新设备请先连接元数据库或导入文献库备份，再同步附件。"
        }
        I18nKey::SyncQueued => "等待前序同步操作完成",
        I18nKey::SyncCancelWaiting => "取消等待",
        I18nKey::SyncChooseDirection => "选择方向",

        I18nKey::WebDavSwitchTitle => "切换 WebDAV 存储",
        I18nKey::WebDavSwitchDescription => {
            "使用本地：上传本地现有附件，覆盖远程对应文件，保留远程其他文件。使用远程：将全部本地受管理附件文件移入系统回收站后切换，不在切换步骤中下载。后续遵循普通同步设置：开启按需下载时打开附件才下载；关闭时自动下载。取消则不保存新配置。"
        }
        I18nKey::WebDavSwitchUseLocal => "使用本地（覆盖远程文件）",
        I18nKey::WebDavSwitchUseRemote => "使用远程（本地文件移入回收站）",
        I18nKey::SyncTargetSwitchInProgress => "正在切换同步目标…",

        I18nKey::Library => "文献库",
        I18nKey::Subscription => "订阅",
        I18nKey::AllLiterature => "所有文献",
        I18nKey::Uncategorized => "未分类文献",
        I18nKey::Trash => "回收站",
        I18nKey::Tags => "标签",
        I18nKey::AllSubscription => "所有订阅",
        I18nKey::Unread => "未读",
        I18nKey::StatusReading => "阅读中",
        I18nKey::StatusRead => "已读",
        I18nKey::FolderNamePlaceholder => "文件夹名称",
        I18nKey::TagNamePlaceholder => "标签名称",
        I18nKey::SearchOrCreateTags => "搜索或创建标签...",
        I18nKey::CreateTag => "创建 \"{}\"",
        I18nKey::Version => "版本",
        I18nKey::EmptyFolder => "当前文件夹为空",
        I18nKey::NoMatchFound => "未找到匹配的文献",
        I18nKey::SearchBoxPlaceholder => "搜索文献、作者或期刊...",
        I18nKey::ManualAdd => "手动添加",
        I18nKey::BibTeXImport => "BibTeX 导入",
        I18nKey::DoiImport => "DOI 导入",
        I18nKey::ArXivImport => "ArXiv 导入",
        I18nKey::DblpSearch => "DBLP 搜索",
        I18nKey::SyncConflicts => "版本冲突",
        I18nKey::NoDuplicatesFound => "未发现重复文献",
        I18nKey::DuplicateSearch => "重复文献搜索",

        // Metadata Selector
        I18nKey::SelectMetadataCandidate => "选择最匹配的元数据",

        // Context Menu
        I18nKey::NewFolder => "新建文件夹",
        I18nKey::EmptyTrash => "清空回收站",
        I18nKey::Rename => "重命名",
        I18nKey::Delete => "删除",
        I18nKey::NewSubscription => "新建订阅",
        I18nKey::OpenInBrowser => "在浏览器中打开",
        I18nKey::MarkAsRead => "标记为已读",
        I18nKey::MarkAsUnread => "标记为未读",
        I18nKey::UpdateSubscription => "更新",
        I18nKey::EditSubscription => "修改",
        I18nKey::Unsubscribe => "删除",
        I18nKey::AddSubscription => "添加新订阅",
        I18nKey::UpdateAllSubscriptions => "更新所有订阅",
        I18nKey::SubscriptionUpdated => "订阅 {} 已更新",
        I18nKey::SubscriptionUpdateFailed => "订阅 {} 更新失败: {}",
        I18nKey::NewSubFolder => "新建子文件夹",
        I18nKey::Edit => "编辑",
        I18nKey::Quit => "退出",
        I18nKey::PermanentDelete => "永久删除",
        I18nKey::CopyCitation => "引用",
        I18nKey::FetchFrom => "从...获取",
        I18nKey::BatchFetchMetadata => "批量更新元数据",
        I18nKey::AddTo => "添加到",
        I18nKey::RestoreTo => "还原到",
        I18nKey::RemoveFromFolder => "从当前文件夹移除",
        I18nKey::RevealInFinder => "在访达中显示",
        I18nKey::RevealInExplorer => "在资源管理器中显示",
        I18nKey::OpenPath => "打开路径",
        I18nKey::ReplaceFile => "更换文件",
        I18nKey::DeleteFile => "彻底删除",
        I18nKey::Export => "导出",
        I18nKey::ExportAnnotatedPdf => "导出带批注 PDF",
        I18nKey::ExportAnnotatedPdfSuccess => "PDF 已导出（含批注）",
        I18nKey::ExportAnnotatedPdfFailed => "导出带批注 PDF 失败",
        I18nKey::ExportAnnotatedPdfNoAnnotations => "该文档暂无批注，无需导出",
        I18nKey::ExportLibrary => "导出文献库",
        I18nKey::ExportLibrarySuccess => "导出成功：文献 {}，附件 {}（跳过 {}），批注 {}",
        I18nKey::ExportLibraryFailed => "导出文献库失败：{}",
        I18nKey::ExportLibrarySelectFolder => "选择导出父目录",
        I18nKey::ImportLibrary => "导入文献库",
        I18nKey::ImportLibrarySuccess => {
            "导入完成：文献沿用 id {} / 冲突新建 {}；附件 {}（拷贝改名 {}，模板重命名 {}）；作者复用 {}；标签复用 {}。重复项请自行「查重」。"
        }
        I18nKey::ImportLibraryFailed => "导入文献库失败：{}",
        I18nKey::ImportLibrarySelectPackage => "选择导出包或其父目录",
        I18nKey::SelectNewFile => "选择新文件",
        I18nKey::Confirm => "确定",
        I18nKey::LoadingMetadata => "正在从远程来源获取元数据...",
        I18nKey::FetchFailed => "获取失败",
        I18nKey::Retry => "重试",
        I18nKey::Close => "关闭",
        I18nKey::ConfirmFetch => "立即抓取",
        I18nKey::FetchFromSource => "从 {} 抓取",
        I18nKey::FetchPlaceholderDoi => "请输入 DOI (例如: 10.1000/xyz123)",
        I18nKey::FetchPlaceholderArxiv => "请输入 ArXiv ID (例如: 2101.12345)",
        I18nKey::FetchPlaceholderBibtex => "请粘贴 BibTeX 文本内容",
        I18nKey::FetchPlaceholderDblp => "请输入文献标题或关键字从 DBLP 搜索",
        I18nKey::FetchPlaceholderOpenAlex => "请输入文献标题或关键字从 OpenAlex 搜索",
        I18nKey::NoContentOrInvalidFormat => "内容为空或格式无效",
        I18nKey::ImportFailed => "导入失败",

        I18nKey::LiteratureEditor => "文献编辑器",
        I18nKey::AuthorPlaceholder => "作者 (逗号分隔)",
        I18nKey::JournalPlaceholder => "期刊/会议/书名",
        I18nKey::Month => "月",
        I18nKey::Day => "日",
        I18nKey::Publisher => "出版商",
        I18nKey::LocalData => "库内数据",
        I18nKey::RemoteData => "新获取数据",
        I18nKey::SubscriptionEditor => "订阅编辑器",
        I18nKey::FeedName => "名称",
        I18nKey::FeedUrl => "订阅地址",
        I18nKey::UpdateInterval => "更新间隔",
        I18nKey::SubscriptionNamePlaceholder => "名称 (例如: arXiv cs.CV)",
        I18nKey::SubscriptionUrlPlaceholder => "订阅地址 (RSS URL)",
        I18nKey::UpdateIntervalPlaceholder => "更新间隔 (小时)",
        I18nKey::Add => "添加",

        I18nKey::SelectedSubscriptionCount => "已选中 {} 个订阅条目",
        I18nKey::AddToLibrary => "添加到文献库",
        I18nKey::UpdatedAt => "更新时间",
        I18nKey::NoSubscriptionSelected => "未选择订阅条目",
        I18nKey::NoAbstract => "暂无摘要",

        I18nKey::CopyCitationTitle => "引用",
        I18nKey::Style => "样式",
        I18nKey::Preview => "预览",
        I18nKey::NoLiteratureSelectedForCitation => "未选中任何文献",
        I18nKey::CitationError => "生成引用失败",
        I18nKey::CitationBibTeX => "BibTeX",
        I18nKey::CitationIeee => "IEEE",
        I18nKey::CopiedToClipboard => "已复制到剪切板",
        I18nKey::CitationSettings => "引用设置",
        I18nKey::AbbreviateJournalInCitation => "引用中缩写期刊名",

        I18nKey::Type => "类型",
        I18nKey::TypeArticle => "期刊论文",
        I18nKey::TypeBook => "书籍",
        I18nKey::TypeConference => "会议论文",
        I18nKey::TypeThesis => "学位论文",
        I18nKey::TypePreprint => "预印本",
        I18nKey::TypeTechnicalReport => "技术报告",
        I18nKey::TypeWebpage => "网页",
        I18nKey::TypeOther => "其他",
        // Literature Detail
        I18nKey::Folders => "所属文件夹",
        I18nKey::Title => "标题",
        I18nKey::Authors => "作者",
        I18nKey::Journal => "期刊",
        I18nKey::Year => "年份",
        I18nKey::Volume => "卷",
        I18nKey::Issue => "期",
        I18nKey::Pages => "页码",
        I18nKey::Url => "URL",
        I18nKey::Doi => "DOI",
        I18nKey::ArXiv => "ArXiv",
        I18nKey::Abstract => "摘要",
        I18nKey::Notes => "笔记",
        I18nKey::Attachments => "附件",
        I18nKey::NoLiteratureSelected => "未选择文献",
        I18nKey::SelectedCount => "已选中 {} 个文献",
        I18nKey::MainFile => "主文件",
        I18nKey::Attachment => "附件",
        I18nKey::SetAsMainFile => "设为主文件",
        I18nKey::SetAsAttachment => "设为附件",
        I18nKey::Expand => "展开全部 ↓",
        I18nKey::Collapse => "收起 ↑",
        I18nKey::Publication => "出版处",
        I18nKey::PublicationAbbreviation => "期刊缩写",
        I18nKey::RelatedLiterature => "关联文献",
        I18nKey::AddCitation => "添加关联",
        I18nKey::References => "参考文献",
        I18nKey::CitedBy => "被引用",
        I18nKey::Settings => "设置",
        I18nKey::Language => "语言",
        I18nKey::Appearance => "外观",
        I18nKey::UiScale => "界面缩放",
        I18nKey::LogLevel => "日志等级",
        I18nKey::NotificationLevel => "通知层级",
        I18nKey::ThemeStyle => "主题样式",
        I18nKey::Theme => "主题",
        I18nKey::Dark => "深色",
        I18nKey::Light => "浅色",
        I18nKey::System => "系统",
        I18nKey::General => "通用",
        I18nKey::SyncReady => "就绪",
        I18nKey::SyncDisabled => "未启用",
        I18nKey::SyncRunning => "正在同步…",
        I18nKey::SyncSetupRequired => "需要配置同步目标",
        I18nKey::SyncDetails => "查看详情",
        I18nKey::SyncOperationFailed => "同步操作失败，请重试或查看日志。",
        I18nKey::SyncTargetChanged => "同步目标或设置已变化，请重新保存并确认。",
        I18nKey::SyncLocalChanged => "本地数据已变化，请重新检查并确认。",
        I18nKey::SyncRemoteChanged => "远端数据已变化或版本不确定，请重新检查。",
        I18nKey::SyncUnsupported => "当前后端不支持此安全操作，未执行写入。",
        I18nKey::SyncLocalUnavailable => "本地文件或记录不可用，请检查后重试。",
        I18nKey::SyncRemoteRecordMissing => {
            "远端缺少预期记录，本地数据已保留。请检查目标，必要时重新确认接入方向。"
        }
        I18nKey::SyncRemoteMissing => "远端文件不存在，现有本地数据已保留。",
        I18nKey::SyncConflictChanged => "记录或冲突内容已变化，请查看刷新后的内容并重新确认。",
        I18nKey::SyncConflictMissing => "冲突记录已不存在，请刷新状态。",
        I18nKey::SyncSetupInterrupted => "同步目标切换已中断或被新设置替换，请重新确认。",
        I18nKey::SyncSetupComplete => "同步目标切换完成",
        I18nKey::SyncTestDatabaseFirst => "请先成功测试当前数据库同步配置",
        I18nKey::SyncTestWebDavFirst => "请先成功测试当前 WebDAV 配置",
        I18nKey::SyncAuthorizeDriveFirst => "请先完成当前 Google Drive 配置的授权",
        I18nKey::SyncKeepLocal => "采用本地",
        I18nKey::SyncTakeRemote => "采用远端",
        I18nKey::SyncErrorBackend => "同步后端未启用或配置不可用。",
        I18nKey::SyncErrorList => "无法读取远端文件清单，请检查连接后重试。",
        I18nKey::SyncErrorTransfer => "文件传输未完成，请检查连接或权限后重试。",
        I18nKey::SyncStageDownload => "下载",
        I18nKey::SyncStageUpload => "上传",
        I18nKey::SyncStageFiles => "附件处理",
        I18nKey::SyncStageSetup => "接入确认",
        I18nKey::SyncErrorNetwork => "网络连接失败或超时",
        I18nKey::SyncErrorAuthentication => "认证失败或访问被拒绝",
        I18nKey::SyncErrorPermission => "没有写入权限",
        I18nKey::SyncErrorDiskFull => "磁盘空间不足",
        I18nKey::SyncErrorData => "数据格式或数据库结构不兼容",
        I18nKey::SyncStateReadFailed => "无法读取同步状态，请查看日志后重试。",
        I18nKey::SyncNoHistory => "暂无同步记录。",
        I18nKey::SyncErrorSummary => "无法保存同步结果，请检查本地存储后重试。",
        I18nKey::SyncConfirmClearLocalDb => "危险操作：请在 30 秒内再次点击以确认清空本地数据库",
        I18nKey::SyncConfirmClearLocalFiles => "危险操作：请在 30 秒内再次点击以确认清空本地文件",
        I18nKey::SyncConfirmClearRemoteDb => "危险操作：请在 30 秒内再次点击以确认清空云端数据库",
        I18nKey::SyncConfirmClearRemoteFiles => "危险操作：请在 30 秒内再次点击以确认清空云端文件",
        I18nKey::SyncLocalDbCleared => "本地数据库已清空",
        I18nKey::SyncLocalFilesTrashed => "本地文件已移入回收站",
        I18nKey::SyncMaintenanceStarted => "操作已开始，请查看日志结果：{}",
        I18nKey::SyncLocalCheckComplete => "本地文件校对完成：共检查 {} 个，缺失 {} 个",
        I18nKey::SyncRemoteVersion => "远端版本",
        I18nKey::SyncLocalHash => "本地校验值",
        I18nKey::SyncFieldOther => "其他字段",
        I18nKey::SyncFieldName => "名称",
        I18nKey::SyncFieldRead => "已读",
        I18nKey::SyncFieldAdded => "已加入文献库",
        I18nKey::SyncFieldDeleted => "已删除",
        I18nKey::SyncFieldSize => "文件大小",
        I18nKey::SyncFieldOrder => "排序",
        I18nKey::SyncFieldDate => "日期",
        I18nKey::SyncFieldInterval => "刷新间隔",
        I18nKey::SyncFieldReference => "关联记录",
        I18nKey::SyncFieldGeometry => "位置与范围",
        I18nKey::SyncFieldColor => "颜色",
        I18nKey::SyncFieldRating => "评分",
        I18nKey::SyncYes => "是",
        I18nKey::SyncNo => "否",
        I18nKey::SyncReadingStatus => "阅读状态",
        I18nKey::SyncToRead => "待读",
        I18nKey::Sync => "云同步",
        I18nKey::About => "关于",
        I18nKey::Cancel => "取消",
        I18nKey::Save => "保存",
        I18nKey::LibrarySettings => "文献库设置",
        I18nKey::AttachmentDir => "附件存储目录",
        I18nKey::AttachmentDirDesc => "所有 PDF 文献及附件将保存在此目录下",
        I18nKey::DatabaseDir => "数据库目录",
        I18nKey::DatabaseDirDesc => "数据库文件存储位置",
        I18nKey::FilenameTemplate => "文件名格式",
        I18nKey::FilenameTemplateDesc => {
            "自定义附件重命名规则。可用变量: {title}, {author}, {year}, {publication}, {firstname}, {lastname}, {firstchartitle}。支持使用 '/' 创建文件夹层级。"
        }
        I18nKey::BatchRename => "重命名",
        I18nKey::BatchRenameCompleted => "批量重命名完成：成功 {}，跳过 {}",
        I18nKey::BatchRenameCompletedWithFailures => {
            "批量重命名完成：成功 {}，跳过 {}，失败 {}。{}"
        }
        I18nKey::BatchRenameFailed => "批量重命名无法继续：{}",
        I18nKey::BatchRenameSourceNotRegularFile => "源文件不存在或不是普通文件：{}",
        I18nKey::BatchRenameSourceNameUnreadable => "源文件名无法解析",
        I18nKey::BatchRenameTargetExists => "目标文件已存在：{}",
        I18nKey::BatchRenameRenameFailed => "文件重命名失败：{}",
        I18nKey::BatchRenameSaveFailed => "文件已改名但记录未保存，无法继续：{}",
        I18nKey::CleanupOrphanedFiles => "清理",
        I18nKey::GeneralOptions => "常规选项",
        I18nKey::AboutDesc => {
            "基于 GPUI 构建的高性能文献管理应用。专注于简洁、流畅且强大的学术阅读与研究体验。"
        }
        I18nKey::Copyright => "© 2026 Lumen. 保留所有权利。",
        // 排序
        I18nKey::SortBy => "排序",
        I18nKey::SortByTitle => "标题",
        I18nKey::SortByAuthor => "作者",
        I18nKey::SortByYear => "年份",
        I18nKey::SortByJournal => "期刊",
        I18nKey::SortAscending => "升序",
        I18nKey::SortDescending => "降序",

        // 同步
        I18nKey::FileSyncLastRun => "最近文件同步",
        I18nKey::FileSyncSummaryUnavailable => "文件同步摘要不可用",
        I18nKey::FileSyncNeedsAttention => "文件同步需要处理：存在冲突、分歧或无法恢复的对象",
        I18nKey::FileSyncWaitingStatus => {
            "附件等待处理：文档正在阅读、存在待处理记录或按需下载未完成"
        }
        I18nKey::SyncSkippedBusy => "已有同步正在进行，本次请求未启动",
        I18nKey::SyncUploaded => "上传",
        I18nKey::SyncDownloaded => "下载",
        I18nKey::SyncDeleted => "删除",
        I18nKey::SyncFailures => "失败",
        I18nKey::SyncWaiting => "等待",
        I18nKey::SyncPendingDownload => "待下载",
        I18nKey::SyncUnknownDivergence => "分歧",
        I18nKey::SyncUnrecoverable => "无法恢复",
        I18nKey::DatabaseSyncNeedsSetup => "请选择数据库同步方向",
        I18nKey::DatabaseSyncSetupDescription => {
            "以本地为准将清空并替换云端的全部 Lumen 数据；以云端为准将替换本地的全部文献、笔记、批注等数据。目标端独有的记录也会删除。附件文件保留，缺失附件按当前下载设置恢复。重建云端前请关闭其他设备的同步；完成后在其他设备选择以云端为准重新接入。取消不会替换任何数据。"
        }
        I18nKey::DatabaseSyncUseLocal => "用本地覆盖云端",
        I18nKey::DatabaseSyncUseRemote => "用云端覆盖本地",
        I18nKey::DatabaseSyncSetupComplete => "数据库替换完成，已恢复增量同步",
        I18nKey::DatabaseSyncConflict => "数据库同步存在冲突",
        I18nKey::DatabaseSyncVersionOnlyConflict => {
            "未发现可展示的业务字段差异，但同步版本不一致。请选择保留哪一端的数据。"
        }
        I18nKey::DatabaseSyncPartialFailure => "数据库同步部分失败",
        I18nKey::DatabaseSyncPendingCount => "待同步的新修改",
        I18nKey::DatabaseSyncPendingLocalChanges => "同步期间产生了新的本地修改，仍待同步",
        I18nKey::DatabaseSyncRemoteVersionRegression => {
            "检测到远端数据版本低于本地同步基线（可能服务器回档），本地数据未被覆盖，请核对服务器备份"
        }
        I18nKey::DatabaseSyncVersionRegressionsCount => "版本回退",
        I18nKey::DatabaseSyncError => "数据库同步错误",
        I18nKey::DatabaseSyncUploaded => "已上传",
        I18nKey::DatabaseSyncDownloaded => "已下载",
        I18nKey::DatabaseSyncConflictsCount => "冲突",
        I18nKey::DatabaseSyncFailuresCount => "失败",
        I18nKey::TestConnection => "测试连接",
        I18nKey::WebDavSettings => "WebDAV 设置",
        I18nKey::EnableWebDav => "启用 WebDAV",
        I18nKey::DatabaseSettings => "云数据库设置",
        I18nKey::EndpointUrl => "服务器地址",
        I18nKey::Username => "用户名",
        I18nKey::Password => "密码",
        I18nKey::RemotePath => "远程路径",
        I18nKey::Host => "主机",
        I18nKey::Port => "端口",
        I18nKey::DatabaseName => "数据库名",
        I18nKey::EnableSSL => "启用 SSL",
        I18nKey::UseRemoteDatabase => "启用远程数据库",
        I18nKey::ConnectionSuccess => "连接成功",
        I18nKey::ConnectionFailed => "连接失败",

        I18nKey::SyncMetadataTab => "元数据同步",
        I18nKey::EnableGoogleDrive => "启用 Google Drive",
        I18nKey::GoogleDriveDesc => "同步附件到 Google Drive",
        I18nKey::ClientId => "客户端 ID",
        I18nKey::ClientSecret => "客户端密钥",
        I18nKey::Authorize => "授权",
        I18nKey::DataManagement => "数据管理",
        I18nKey::ClearLocalDb => "清空本地数据库",
        I18nKey::ClearLocalFiles => "清空本地文件",
        I18nKey::CheckLocalFiles => "校对本地文件",
        I18nKey::ClearCloudDb => "清空云数据库",
        I18nKey::ClearCloudFiles => "清空云端文件",

        // PDF Viewer
        I18nKey::PdfViewerSettings => "PDF 阅读器设置",
        I18nKey::PdfViewerSettingsDesc => "自定义打开 PDF 文件的应用程序",
        I18nKey::UseCustomPdfViewer => "使用自定义 PDF 阅读器",
        I18nKey::PdfViewerPathMacos => "macOS 应用程序",
        I18nKey::PdfViewerPathWindows => "Windows 程序",
        // Network Proxy
        I18nKey::NetworkProxySettings => "网络代理",
        I18nKey::EnableProxyServer => "启用自定义代理服务器",
        I18nKey::ProxyAddress => "代理服务器地址",
        I18nKey::ProxyDesc => "支持 HTTP, HTTPS 或 SOCKS5 协议，例如 http://127.0.0.1:7890",

        // Service Errors
        // Error/Notification
        I18nKey::FileNotFoundTitle => "文件未找到",
        I18nKey::FileNotFoundMsg => "路径 {:?} 不存在",
        I18nKey::DataConsistentTitle => "数据一致",
        I18nKey::DataConsistentMsg => "获取到的元数据与本地现有数据完全一致，无需进行合并操作。",
        I18nKey::LiteratureMergedMsg => {
            "文献《{}》的副本内容与主文献完全一致，已自动将其移至回收站。"
        }

        // Fetch Error Tips
        I18nKey::FetchFailedArxiv => "该文献没有 ArXiv ID 或相关链接，无法从 ArXiv 获取元数据。",
        I18nKey::FetchFailedDblp => "文献标题为空，无法在 DBLP 进行搜索。",
        I18nKey::FetchFailedCrossref => {
            "该文献没有 DOI 字段或字段为空，无法从 Crossref 获取元数据。"
        }
        I18nKey::FetchFailedOpenAlex => "文献 DOI 和标题均为空，无法在 OpenAlex 进行搜索。",

        // Batch Update
        I18nKey::BatchUpdatingMetadata => "正在批量更新元数据 ({}/{})",

        // Settings - Translation
        I18nKey::TranslationSettings => "翻译设置",
        I18nKey::TranslationSettingsDesc => "配置 PDF 阅读器的翻译引擎和 API 密钥。",
        I18nKey::TranslationEngine => "翻译引擎",
        I18nKey::TranslationSettingsTab => "翻译",
        I18nKey::NoApiKeyRequired => "当前引擎无需 API Key，可直接使用。",
        I18nKey::AiBackend => "AI 后端",
        I18nKey::NiuTransApiKey => "小牛翻译 API Key",
        I18nKey::GoogleApiKey => "Google Cloud API Key",
        I18nKey::BaiduApiKey => "百度翻译 AppID#Key",
        I18nKey::YoudaoApiKey => "有道智云 AppID#Key",
        I18nKey::DeepLApiKey => "DeepL API Key",
        I18nKey::AiApiKey => "AI API 密钥",
        I18nKey::AiApiBase => "API 地址",
        I18nKey::AiModel => "模型",
        I18nKey::AiContextWindow => "上下文窗口大小",
        I18nKey::AiCompressionStrategy => "压缩策略",
        I18nKey::SlidingWindow => "滑动窗口",
        I18nKey::SummaryCompression => "摘要压缩",
        I18nKey::AiBackendName => "名称",
        I18nKey::AiBackendType => "类型",
        I18nKey::AiAddBackend => "添加后端",
        I18nKey::AiActive => "当前",
        I18nKey::AiNoBackends => "未配置任何 AI 后端",
        I18nKey::TargetLanguage => "目标语言",
        I18nKey::EngineGoogleFree => "Google (免费)",
        I18nKey::EngineBingFree => "Bing (免费)",
        I18nKey::EngineGoogleCloud => "Google Cloud",
        I18nKey::EngineNiuTrans => "小牛翻译",
        I18nKey::EngineBaidu => "百度翻译",
        I18nKey::EngineYoudao => "有道翻译",
        I18nKey::EngineDeeplFree => "DeepL Free",
        I18nKey::EngineDeeplPro => "DeepL Pro",
        I18nKey::EngineAi => "AI",
        I18nKey::AiBackendsSettingsTab => "AI 后端",
        I18nKey::AiChatSettingsTab => "AI 对话",
        I18nKey::DefaultSystemPrompt => "默认系统提示词",
        I18nKey::BackendSelection => "后端选择",
        I18nKey::ActiveBackend => "当前后端",
        I18nKey::EnableThinking => "启用思考过程",
        I18nKey::InternalReaderDesc => "不启用外部阅读器时，PDF 将使用内置阅读器打开",
        // PDF View - Notes
        I18nKey::EditNotesMarkdown => "编辑笔记 (Markdown)",

        // Feed
        // Bookmark
        I18nKey::UnnamedBookmark => "未命名书签",
        I18nKey::SelectMacosPdfReader => "选择 macOS PDF 阅读器",
        I18nKey::SelectWindowsPdfReader => "选择 Windows PDF 阅读器",

        // Pdf Viewer
        I18nKey::NotePlaceholder => "输入笔记内容...",
        I18nKey::ViewNote => "查看笔记",
        I18nKey::AddNote => "添加笔记",
        I18nKey::Highlight => "高亮",
        I18nKey::Underline => "下划线",
        I18nKey::LoadingOutline => "正在加载目录...",
        I18nKey::NoOutline => "此文档没有目录",
        I18nKey::RectangleAnnotation => "矩形",
        I18nKey::PageRange => "第 {}-{} 页",
        I18nKey::SinglePage => "第 {} 页",
        I18nKey::SelectTextToTranslate => "选中文本开始翻译",
        I18nKey::Translate => "翻译",
        I18nKey::OriginalSection => "原文",
        I18nKey::TranslationSection => "译文",
        I18nKey::Translating => "正在翻译...",
        I18nKey::TranslationPending => "译文待翻译",
        I18nKey::NoNotes => "暂无笔记",
        I18nKey::CopyAsImage => "复制为图片",
        I18nKey::PdfEngineError => "PDF 渲染引擎出错",
        I18nKey::CloseWindow => "关闭此窗口",
        I18nKey::TranslationNotImplemented => "翻译功能未实现",
        I18nKey::CreatePip => "新建画中画",
        I18nKey::DeletePage => "删除页面",
        I18nKey::SaveAsImage => "另存为图片",

        // Pdf Viewer - AI Chat
        I18nKey::Chat => "AI 对话",
        I18nKey::NewChat => "新建对话",
        I18nKey::ChatInputPlaceholder => "输入消息...",
        I18nKey::NoChatSessions => "暂无对话",
        I18nKey::DeleteChat => "删除对话",
        I18nKey::SendSelection => "发送选中文本",
        I18nKey::QuoteLabel => "引用",
        I18nKey::AttachFile => "上传附件",
        I18nKey::NoAttachments => "暂无附件",
        I18nKey::AiThinking => "思考中...",
        I18nKey::BackToSessions => "返回对话列表",
        I18nKey::EditSystemPrompt => "编辑提示词",
        I18nKey::DefaultChatTitle => "对话",
        I18nKey::ChatSessionDeleted => "对话已删除",

        // PDF Search
        I18nKey::SearchInPdf => "搜索 PDF",
        I18nKey::SearchInputPlaceholder => "输入搜索关键词...",

        // Native macOS Menu
        I18nKey::Hide => "隐藏 Lumen",
        I18nKey::HideOthers => "隐藏其他",
        I18nKey::ShowAll => "显示全部",
        I18nKey::Services => "服务",

        I18nKey::AttachmentDownloading => "正在从远端下载附件文件...",
        I18nKey::AttachmentPendingDownloadNotice => "该附件仍有待处理的按需同步状态",
        I18nKey::AttachmentUnrecoverableMissingNotice => "远端对象不存在，该文件无法恢复",
        I18nKey::AttachmentFileConflictNotice => "本地与远端文件均发生变化，已阻止自动覆盖",
        I18nKey::AttachmentUnknownDivergenceNotice => {
            "缺少可信基准线或两端内容分歧，已阻止自动覆盖"
        }
        I18nKey::AttachmentRestoreFailedNotice => "附件恢复失败，请检查网络连接或远端存储权限",
        I18nKey::AttachmentOpenFailedNotice => "使用外部程序打开附件失败",
    }
}
