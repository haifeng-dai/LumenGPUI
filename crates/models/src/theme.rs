use gpui::Hsla;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
/// 基础颜色集 —— 控制整个 app 的基础外观
///
/// 这些字段映射到 gpui-component 的每个 UI 组件（弹窗、输入框、按钮、标签页等）。
/// 在 `one.json` 中同时写入 `light` 和 `dark` 两个版本。
///
/// 色值支持：
///   - 6 位 hex：`#ff0000`
///   - 8 位 hex（带透明度）：`#ff000080`
///   - 命名色：`"red-500"`, `"neutral-200"`
///   - 渐变色
#[derive(Default)]
pub struct ThemeColors {
    // ── 文字色 ──
    /// 主文字颜色。大部分正文、标签、列表项的文字
    pub foreground: Option<String>,
    /// 次要文字颜色。提示文字、辅助信息、占位符
    pub muted_foreground: Option<String>,
    /// 弹窗/下拉菜单中的文字颜色。与 popover 背景搭配
    pub popover_foreground: Option<String>,
    /// 链接文字颜色。可点击的链接或超链接样式文字
    pub link: Option<String>,

    // ── 背景色 ──
    /// 应用主背景色。中间文献列表区域、整个窗口的底层背景
    pub background: Option<String>,
    /// 标题栏背景色。窗口最顶部的标题栏底色
    pub title_bar: Option<String>,
    /// 标题栏下边框颜色。标题栏底部的分割线
    pub title_bar_border: Option<String>,
    /// 左侧栏背景色。文件夹/标签/订阅列表的侧边栏底色
    pub sidebar: Option<String>,
    /// 侧栏中选中/高亮区域的颜色。侧栏选中项的背景色
    pub sidebar_accent: Option<String>,
    /// 柔和背景色。设置页内的次级卡片、hover 时的背景
    pub muted: Option<String>,
    /// 强调色背景。列表选中项、选中标签的背景
    pub accent: Option<String>,
    /// 主色调。链接、按钮主色、选中文字、进度条、开关等
    pub primary: Option<String>,
    /// 次要色背景。次要按钮、次要标签的背景
    pub secondary: Option<String>,
    /// 危险/删除色。删除按钮、错误状态的红色
    pub danger: Option<String>,
    /// 成功色。绿色对勾、已完成状态
    pub success: Option<String>,
    /// 警告色。黄色警告标记
    pub warning: Option<String>,
    /// 信息色。蓝色信息提示
    pub info: Option<String>,
    /// 弹窗/下拉菜单背景色。弹出菜单、下拉选择框的底色
    pub popover: Option<String>,
    /// 状态栏背景色。底部状态栏底色
    pub status_bar: Option<String>,
    /// 状态栏边框色。状态栏顶部分割线
    pub status_bar_border: Option<String>,
    /// 骨架屏加载态背景。内容未加载完时的占位色块
    pub skeleton: Option<String>,
    /// 进度条颜色。加载进度条、扫描进度条的填充色
    pub progress_bar: Option<String>,
    /// 遮罩层颜色。弹窗背后半透明遮罩
    pub overlay: Option<String>,

    // ── 前景/强调文字 ──
    /// 强调色上的文字颜色。与 accent 背景搭配的文字
    pub accent_foreground: Option<String>,
    /// 主色上的文字颜色。与 primary 背景搭配的文字
    pub primary_foreground: Option<String>,
    /// 危险色上的文字颜色。与 danger 背景搭配的文字
    pub danger_foreground: Option<String>,
    /// 侧栏中的文字颜色。侧栏列表项的文字
    pub sidebar_foreground: Option<String>,
    /// 按钮上的文字颜色。普通按钮中的文字
    pub button_foreground: Option<String>,

    // ── 边框 ──
    /// 通用边框色。卡片、弹窗、输入框的边框
    pub border: Option<String>,
    /// 侧栏边框色。侧栏与中间区域之间的分割线
    pub sidebar_border: Option<String>,
    /// 输入框边框色。输入框、下拉框的边框
    pub input: Option<String>,

    // ── 控件色 ──
    /// 按钮背景色（默认状态）
    pub button: Option<String>,
    /// 按钮悬浮背景色（鼠标悬停时）
    pub button_hover: Option<String>,
    /// 按钮按下背景色（鼠标按下时）
    pub button_active: Option<String>,
    /// 标签页背景色（非活动标签）
    pub tab: Option<String>,
    /// 标签页背景色（活动标签）
    pub tab_active: Option<String>,
    /// 标签页文字颜色
    pub tab_foreground: Option<String>,
    /// 标签栏背景色（标签页所在条的背景）
    pub tab_bar: Option<String>,
    /// TabBar segmented background color.
    pub tab_bar_segmented: Option<String>,
    /// Tab active foreground color.
    pub tab_active_foreground: Option<String>,
    /// 输入光标颜色。输入框中闪动的竖线
    pub caret: Option<String>,
    /// 文字选中高亮色。鼠标拖动选择文字时的背景
    pub selection: Option<String>,
    /// 焦点环颜色。输入框聚焦时的外发光环
    pub ring: Option<String>,
    /// 滚动条滑块颜色。可滚动区域的滚动条滑块
    pub scrollbar_thumb: Option<String>,
    /// Scrollbar track color.
    pub scrollbar: Option<String>,
    /// Scrollbar thumb hover color.
    pub scrollbar_thumb_hover: Option<String>,
    /// Secondary control colors.
    pub secondary_hover: Option<String>,
    pub secondary_active: Option<String>,
    pub secondary_foreground: Option<String>,
    /// Primary hover/active colors.
    pub primary_hover: Option<String>,
    pub primary_active: Option<String>,
    /// Danger hover/active colors.
    pub danger_hover: Option<String>,
    pub danger_active: Option<String>,
    /// Foreground colors for semantic colors.
    pub success_foreground: Option<String>,
    pub warning_foreground: Option<String>,
    pub info_foreground: Option<String>,
    /// Link hover/active colors.
    pub link_hover: Option<String>,
    pub link_active: Option<String>,
    /// List colors.
    pub list: Option<String>,
    pub list_hover: Option<String>,
    pub list_active: Option<String>,
    pub list_active_border: Option<String>,
    /// Sidebar accent foreground.
    pub sidebar_accent_foreground: Option<String>,
    /// Window border color.
    pub window_border: Option<String>,
    /// Secondary button colors.
    pub button_secondary: Option<String>,
    pub button_secondary_hover: Option<String>,
    pub button_secondary_active: Option<String>,
    pub button_secondary_foreground: Option<String>,
    /// Primary button colors.
    pub button_primary: Option<String>,
    pub button_primary_hover: Option<String>,
    pub button_primary_active: Option<String>,
    pub button_primary_foreground: Option<String>,
    /// Danger button colors.
    pub button_danger: Option<String>,
    pub button_danger_hover: Option<String>,
    pub button_danger_active: Option<String>,
    pub button_danger_foreground: Option<String>,

    // ── 功能色 ──
    /// 红色（语义色）。用于错误、删除、危险图标
    pub red: Option<String>,
    /// 浅红色。比 red 更浅的红色，用于次要错误提示
    pub red_light: Option<String>,
    /// 绿色（语义色）。用于成功、完成的图标和文字
    pub green: Option<String>,
    /// 蓝色（语义色）。用于信息、链接的图标
    pub blue: Option<String>,
    /// 黄色（语义色）。用于警告、注意的图标
    pub yellow: Option<String>,
}

impl ThemeColors {
    /// 默认浅色主题的基础配色（对齐 NSH `src/views/theme.ts`）
    #[must_use]
    pub fn light_default() -> Self {
        Self {
            foreground: Some("#1c1c1e".to_string()),
            muted_foreground: Some("#71717a".to_string()),
            popover_foreground: Some("#1c1c1e".to_string()),
            link: Some("#007aff".to_string()),
            background: Some("#ffffff".to_string()),
            title_bar: Some("#f7f7f8".to_string()),
            title_bar_border: Some("#e5e5e7".to_string()),
            sidebar: Some("#f7f7f8".to_string()),
            sidebar_foreground: Some("#1c1c1e".to_string()),
            sidebar_border: Some("#e5e5e7".to_string()),
            tab_bar: Some("#f7f7f8".to_string()),
            tab_bar_segmented: Some("#f4f4f5".to_string()),
            tab_active: Some("#e4e4e7".to_string()),
            tab_active_foreground: Some("#1c1c1e".to_string()),
            tab_foreground: Some("#71717a".to_string()),
            muted: Some("#f4f4f5".to_string()),
            secondary: Some("#f4f4f5".to_string()),
            accent: Some("#e5f1ff".to_string()),
            accent_foreground: Some("#007aff".to_string()),
            primary: Some("#007aff".to_string()),
            primary_foreground: Some("#ffffff".to_string()),
            danger: Some("#dc2626".to_string()),
            danger_foreground: Some("#ffffff".to_string()),
            popover: Some("#ffffff".to_string()),
            border: Some("#e5e5e7".to_string()),
            input: Some("#e5e5e7".to_string()),
            selection: Some("#007aff".to_string()),
            red: Some("#ef4444".to_string()),
            yellow: Some("#eab308".to_string()),
            blue: Some("#3b82f6".to_string()),
            green: Some("#22c55e".to_string()),
            ..Self::default()
        }
    }

    /// 默认深色主题的基础配色（对齐 NSH `src/views/theme.ts`）
    #[must_use]
    pub fn dark_default() -> Self {
        Self {
            foreground: Some("#efeff1".to_string()),
            muted_foreground: Some("#a1a1aa".to_string()),
            popover_foreground: Some("#efeff1".to_string()),
            link: Some("#388bfd".to_string()),
            background: Some("#121316".to_string()),
            title_bar: Some("#18191c".to_string()),
            title_bar_border: Some("#282a2e".to_string()),
            sidebar: Some("#18191c".to_string()),
            sidebar_foreground: Some("#efeff1".to_string()),
            sidebar_border: Some("#282a2e".to_string()),
            tab_bar: Some("#18191c".to_string()),
            tab_bar_segmented: Some("#202124".to_string()),
            tab_active: Some("#34363a".to_string()),
            tab_active_foreground: Some("#efeff1".to_string()),
            tab_foreground: Some("#a1a1aa".to_string()),
            muted: Some("#202124".to_string()),
            secondary: Some("#202124".to_string()),
            accent: Some("#1c2d42".to_string()),
            accent_foreground: Some("#388bfd".to_string()),
            primary: Some("#388bfd".to_string()),
            primary_foreground: Some("#ffffff".to_string()),
            danger: Some("#f87171".to_string()),
            danger_foreground: Some("#121316".to_string()),
            popover: Some("#18191c".to_string()),
            border: Some("#282a2e".to_string()),
            input: Some("#282a2e".to_string()),
            selection: Some("#388bfd".to_string()),
            red: Some("#d32f2f".to_string()),
            yellow: Some("#f59e0b".to_string()),
            blue: Some("#2563eb".to_string()),
            green: Some("#16a34a".to_string()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
/// 表面颜色集 —— 控制各种交互状态的衍生色
///
/// 这些字段是 Lumen 自定义的，不来自 gpui-component。
/// 它们原本是通过 `theme.xxx.opacity(0.N)` 计算得到的视觉层次，
/// 现在改为直接配置最终色值，便于你精确控制每个交互状态。
///
/// 在 `one.json` 中写入 `surface_light` / `surface_dark` 两个对象。
/// 色值使用 8 位 hex（RRGGBBAA），末尾两位是透明度：
///   `19` = 10%,  `4d` = 30%,  `80` = 50%,  `cc` = 80%,  `e6` = 90%
///
/// 字段按功能分组而非透明度分组。
#[derive(Default)]
pub struct SurfaceColors {
    // ── 选中 / 活动状态 ──
    /// 【选中计数字色】选中项右侧数量的文字颜色
    pub selected_text: Option<String>,
    /// 【极弱选中背景】拖放文件夹区域、文献对比表中选中差异列的极微弱高亮
    pub selected_faint: Option<String>,
    /// 【拖放目标悬停】拖拽文献到文件夹时，目标文件夹的背景高亮
    pub selected_hover: Option<String>,

    // ── 悬停状态 ──
    /// 【标签选择器选中】弹窗中标签选择器的当前聚焦项背景
    pub hover_bg: Option<String>,
    /// 【列表行悬停】中间文献列表每行悬浮时的背景
    pub hover_highlight: Option<String>,
    /// 【侧栏悬停】侧栏「标签」header 悬浮时背景
    pub hover_folder: Option<String>,

    // ── 按钮 ──
    /// 【危险按钮悬停】所有弹窗的关闭/删除按钮悬浮时的红色背景
    pub danger_hover: Option<String>,
    /// 【标签关闭悬停】主窗口标签页上关闭按钮悬浮时的背景
    pub danger_ghost: Option<String>,
    /// 【窗口控制按钮悬停】设置窗口最小化/最大化按钮悬浮背景
    pub window_button_hover: Option<String>,

    // ── 区域层次 ──
    /// 【AI 卡片背景】设置页 AI 供应商卡片底色
    pub card_bg: Option<String>,
    /// 【可展开区域背景】同步设置、代理设置等折叠区域底色
    pub section_bg: Option<String>,
    /// 【提示框背景】“无需 API Key” 等提示信息框底色
    pub info_bg: Option<String>,

    // ── 边框 / 分隔线 ──
    /// 【弱分隔线】标签容器上边框、设置窗口参数区域分割线等弱线条
    pub border_faint: Option<String>,

    // ── 功能杂项 ──
    /// 【模式选择器激活态】主题模式（浅色/深色/跟随系统）选中项的底色
    pub chip_bg: Option<String>,
    /// 【侧栏非活动标签】设置页左侧「通用」「同步」「AI」等非活动标签的文字色
    pub sidebar_tab_inactive: Option<String>,
    /// 【底部拖放遮罩】文献详情页底部文件拖放提示区域的半透明遮罩
    pub drop_overlay: Option<String>,
    /// 【禁用标签文字】输入框禁用时标签文字的颜色
    pub label_disabled: Option<String>,

    // extended derived tokens
    /// Root application background (Arca app).
    pub app: Option<String>,
    /// Main content canvas background (Arca canvas).
    pub canvas: Option<String>,
    /// Input field background (Arca field).
    pub field: Option<String>,
    /// Divider line color (Arca divider).
    pub divider: Option<String>,
    /// Secondary button rim (Arca button_rim).
    pub button_rim: Option<String>,
    /// Secondary button rim border (Arca button_rim_border).
    pub button_rim_border: Option<String>,
    /// Soft accent background (Arca accent_soft).
    pub accent_soft: Option<String>,
    /// Soft danger background (Arca danger_soft).
    pub danger_soft: Option<String>,
    /// Soft warning background (Arca warning_soft).
    pub warning_soft: Option<String>,
    /// Soft success background (Arca success_soft).
    pub success_soft: Option<String>,
    /// Selected navigation border (Arca navigation_selected_border).
    pub navigation_selected_border: Option<String>,
}

/// 已解析（最终色值）的表面颜色集，直接供渲染使用。
#[derive(Clone)]
pub struct ResolvedSurface {
    pub selected_text: Hsla,
    pub selected_faint: Hsla,
    pub selected_hover: Hsla,
    pub hover_bg: Hsla,
    pub hover_highlight: Hsla,
    pub hover_folder: Hsla,
    pub danger_hover: Hsla,
    pub danger_ghost: Hsla,
    pub window_button_hover: Hsla,
    pub card_bg: Hsla,
    pub section_bg: Hsla,
    pub info_bg: Hsla,
    pub border_faint: Hsla,
    pub chip_bg: Hsla,
    pub sidebar_tab_inactive: Hsla,
    pub drop_overlay: Hsla,
    pub label_disabled: Hsla,
    pub app: Hsla,
    pub canvas: Hsla,
    pub field: Hsla,
    pub divider: Hsla,
    pub button_rim: Hsla,
    pub button_rim_border: Hsla,
    pub accent_soft: Hsla,
    pub danger_soft: Hsla,
    pub warning_soft: Hsla,
    pub success_soft: Hsla,
    pub navigation_selected_border: Hsla,
}

impl Default for ResolvedSurface {
    fn default() -> Self {
        Self {
            selected_text: gpui::transparent_black(),
            selected_faint: gpui::transparent_black(),
            selected_hover: gpui::transparent_black(),
            hover_bg: gpui::transparent_black(),
            hover_highlight: gpui::transparent_black(),
            hover_folder: gpui::transparent_black(),
            danger_hover: gpui::transparent_black(),
            danger_ghost: gpui::transparent_black(),
            window_button_hover: gpui::transparent_black(),
            card_bg: gpui::transparent_black(),
            section_bg: gpui::transparent_black(),
            info_bg: gpui::transparent_black(),
            border_faint: gpui::transparent_black(),
            chip_bg: gpui::transparent_black(),
            sidebar_tab_inactive: gpui::transparent_black(),
            drop_overlay: gpui::transparent_black(),
            label_disabled: gpui::transparent_black(),
            app: gpui::transparent_black(),
            canvas: gpui::transparent_black(),
            field: gpui::transparent_black(),
            divider: gpui::transparent_black(),
            button_rim: gpui::transparent_black(),
            button_rim_border: gpui::transparent_black(),
            accent_soft: gpui::transparent_black(),
            danger_soft: gpui::transparent_black(),
            warning_soft: gpui::transparent_black(),
            success_soft: gpui::transparent_black(),
            navigation_selected_border: gpui::transparent_black(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// 一套完整主题方案（含 light / dark / 表面色）
pub struct ThemeScheme {
    pub name: String,
    pub light: ThemeColors,
    pub dark: ThemeColors,
    #[serde(default)]
    pub surface_light: SurfaceColors,
    #[serde(default)]
    pub surface_dark: SurfaceColors,
}

/// Built-in Arca theme scheme name.
pub const ARCA_THEME_NAME: &str = "Arca";

impl ThemeColors {
    /// Arca dark palette (migrated from frontend/src/theme.rs, default mint accent).
    #[must_use]
    pub fn arca_dark() -> Self {
        let s = |v: &str| Some(v.to_string());
        Self {
            foreground: s("#e8efe9"),
            muted_foreground: s("#aab6ad"),
            popover_foreground: s("#e8efe9"),
            link: s("#baf4cd"),
            link_hover: s("#baf4cd"),
            link_active: s("#baf4cd"),
            background: s("#242725"),
            title_bar: s("#1b241f"),
            title_bar_border: s("#354139"),
            sidebar: s("#1b241f"),
            sidebar_accent: s("#354b3a"),
            sidebar_accent_foreground: s("#e8efe9"),
            sidebar_foreground: s("#e8efe9"),
            sidebar_border: s("#354139"),
            muted: s("#242d27"),
            accent: s("#baf4cd"),
            accent_foreground: s("#13281f"),
            primary: s("#baf4cd"),
            primary_hover: s("#baf4cd"),
            primary_active: s("#baf4cd"),
            primary_foreground: s("#13281f"),
            secondary: s("#202923"),
            secondary_hover: s("#303a33"),
            secondary_active: s("#293d31"),
            secondary_foreground: s("#e8efe9"),
            danger: s("#f2a0a0"),
            danger_hover: s("#f2a0a0"),
            danger_active: s("#f2a0a0"),
            danger_foreground: s("#482526"),
            success: s("#a2d9b1"),
            success_foreground: s("#213b2b"),
            warning: s("#e6b45f"),
            warning_foreground: s("#40331e"),
            info: s("#aab6ad"),
            info_foreground: s("#202923"),
            popover: s("#202923"),
            status_bar: s("#202923"),
            status_bar_border: s("#354139"),
            skeleton: s("#242d27"),
            progress_bar: s("#baf4cd"),
            border: s("#354139"),
            input: s("#354139"),
            list: s("#202923"),
            list_hover: s("#303a33"),
            list_active: s("#293d31"),
            list_active_border: s("#baf4cd"),
            button: s("#242d27"),
            button_hover: s("#303a33"),
            button_active: s("#293d31"),
            button_foreground: s("#e8efe9"),
            button_secondary: s("#242d27"),
            button_secondary_hover: s("#303a33"),
            button_secondary_active: s("#293d31"),
            button_secondary_foreground: s("#e8efe9"),
            button_primary: s("#baf4cd"),
            button_primary_hover: s("#baf4cd"),
            button_primary_active: s("#baf4cd"),
            button_primary_foreground: s("#13281f"),
            button_danger: s("#482526"),
            button_danger_hover: s("#482526"),
            button_danger_active: s("#482526"),
            button_danger_foreground: s("#f2a0a0"),
            tab: s("#1b241f"),
            tab_active: s("#202923"),
            tab_active_foreground: s("#e8efe9"),
            tab_foreground: s("#aab6ad"),
            tab_bar: s("#1b241f"),
            tab_bar_segmented: s("#242d27"),
            caret: s("#baf4cd"),
            selection: s("#293d31"),
            ring: s("#baf4cd"),
            scrollbar: s("#3541394d"),
            scrollbar_thumb: s("#baf4cd80"),
            scrollbar_thumb_hover: s("#baf4cd"),
            window_border: s("#35413900"),
            red: s("#f2a0a0"),
            red_light: s("#482526"),
            green: s("#a2d9b1"),
            blue: s("#9cceff"),
            yellow: s("#e6b45f"),
            ..Self::default()
        }
    }

    /// Arca light palette (migrated from frontend/src/theme.rs, default mint accent).
    #[must_use]
    pub fn arca_light() -> Self {
        let s = |v: &str| Some(v.to_string());
        Self {
            foreground: s("#18231d"),
            muted_foreground: s("#5c6a60"),
            popover_foreground: s("#18231d"),
            link: s("#176444"),
            link_hover: s("#176444"),
            link_active: s("#176444"),
            background: s("#ecefec"),
            title_bar: s("#e9eee9"),
            title_bar_border: s("#d8e0d9"),
            sidebar: s("#e9eee9"),
            sidebar_accent: s("#cfe8d4"),
            sidebar_accent_foreground: s("#18231d"),
            sidebar_foreground: s("#18231d"),
            sidebar_border: s("#d8e0d9"),
            muted: s("#f8faf7"),
            accent: s("#176444"),
            accent_foreground: s("#ffffff"),
            primary: s("#176444"),
            primary_hover: s("#176444"),
            primary_active: s("#176444"),
            primary_foreground: s("#ffffff"),
            secondary: s("#ffffff"),
            secondary_hover: s("#e0e7e1"),
            secondary_active: s("#e0f2e5"),
            secondary_foreground: s("#18231d"),
            danger: s("#a42c37"),
            danger_hover: s("#a42c37"),
            danger_active: s("#a42c37"),
            danger_foreground: s("#fbe9e9"),
            success: s("#176444"),
            success_foreground: s("#e6f4e9"),
            warning: s("#855519"),
            warning_foreground: s("#fbf1dc"),
            info: s("#5c6a60"),
            info_foreground: s("#ffffff"),
            popover: s("#ffffff"),
            status_bar: s("#ffffff"),
            status_bar_border: s("#d8e0d9"),
            skeleton: s("#f8faf7"),
            progress_bar: s("#176444"),
            border: s("#d8e0d9"),
            input: s("#d8e0d9"),
            list: s("#ffffff"),
            list_hover: s("#e0e7e1"),
            list_active: s("#e0f2e5"),
            list_active_border: s("#176444"),
            button: s("#f8faf7"),
            button_hover: s("#e0e7e1"),
            button_active: s("#e0f2e5"),
            button_foreground: s("#18231d"),
            button_secondary: s("#f8faf7"),
            button_secondary_hover: s("#e0e7e1"),
            button_secondary_active: s("#e0f2e5"),
            button_secondary_foreground: s("#18231d"),
            button_primary: s("#176444"),
            button_primary_hover: s("#176444"),
            button_primary_active: s("#176444"),
            button_primary_foreground: s("#ffffff"),
            button_danger: s("#fbe9e9"),
            button_danger_hover: s("#fbe9e9"),
            button_danger_active: s("#fbe9e9"),
            button_danger_foreground: s("#a42c37"),
            tab: s("#e9eee9"),
            tab_active: s("#ffffff"),
            tab_active_foreground: s("#18231d"),
            tab_foreground: s("#5c6a60"),
            tab_bar: s("#e9eee9"),
            tab_bar_segmented: s("#f8faf7"),
            caret: s("#176444"),
            selection: s("#e0f2e5"),
            ring: s("#176444"),
            scrollbar: s("#d8e0d94d"),
            scrollbar_thumb: s("#17644480"),
            scrollbar_thumb_hover: s("#176444"),
            window_border: s("#d8e0d900"),
            red: s("#a42c37"),
            red_light: s("#fbe9e9"),
            green: s("#176444"),
            blue: s("#165fa5"),
            yellow: s("#855519"),
            ..Self::default()
        }
    }
}

impl SurfaceColors {
    #[must_use]
    pub fn arca_dark() -> Self {
        let s = |v: &str| Some(v.to_string());
        Self {
            selected_text: s("#baf4cdcc"),
            selected_faint: s("#baf4cd0d"),
            selected_hover: s("#baf4cd26"),
            hover_bg: s("#303a33"),
            hover_highlight: s("#303a33"),
            hover_folder: s("#303a33"),
            danger_hover: s("#f2a0a0"),
            danger_ghost: s("#482526"),
            window_button_hover: s("#303a33"),
            card_bg: s("#202923"),
            section_bg: s("#242d27"),
            info_bg: s("#22392d"),
            border_faint: s("#2a342d"),
            chip_bg: s("#293d31"),
            sidebar_tab_inactive: s("#aab6ad"),
            drop_overlay: s("#202923e6"),
            label_disabled: s("#87948b80"),
            app: s("#131a16"),
            canvas: s("#242725"),
            field: s("#111713"),
            divider: s("#2a342d"),
            button_rim: s("#303a33"),
            button_rim_border: s("#49564c"),
            accent_soft: s("#22392d"),
            danger_soft: s("#482526"),
            warning_soft: s("#40331e"),
            success_soft: s("#213b2b"),
            navigation_selected_border: s("#4b654f"),
        }
    }

    #[must_use]
    pub fn arca_light() -> Self {
        let s = |v: &str| Some(v.to_string());
        Self {
            selected_text: s("#176444cc"),
            selected_faint: s("#1764440d"),
            selected_hover: s("#17644426"),
            hover_bg: s("#e0e7e1"),
            hover_highlight: s("#e0e7e1"),
            hover_folder: s("#e0e7e1"),
            danger_hover: s("#a42c37"),
            danger_ghost: s("#fbe9e9"),
            window_button_hover: s("#e0e7e1"),
            card_bg: s("#ffffff"),
            section_bg: s("#f8faf7"),
            info_bg: s("#e5f4e9"),
            border_faint: s("#e3e9e4"),
            chip_bg: s("#e0f2e5"),
            sidebar_tab_inactive: s("#5c6a60"),
            drop_overlay: s("#ffffffe6"),
            label_disabled: s("#6b786e80"),
            app: s("#f4f6f2"),
            canvas: s("#ecefec"),
            field: s("#ffffff"),
            divider: s("#e3e9e4"),
            button_rim: s("#e0e7e1"),
            button_rim_border: s("#bdcbbf"),
            accent_soft: s("#e5f4e9"),
            danger_soft: s("#fbe9e9"),
            warning_soft: s("#fbf1dc"),
            success_soft: s("#e6f4e9"),
            navigation_selected_border: s("#afd1b6"),
        }
    }
}

/// Themes compiled into the application binary.
#[must_use]
pub fn builtin_themes() -> Vec<ThemeScheme> {
    vec![ThemeScheme {
        name: ARCA_THEME_NAME.to_string(),
        light: ThemeColors::arca_light(),
        dark: ThemeColors::arca_dark(),
        surface_light: SurfaceColors::arca_light(),
        surface_dark: SurfaceColors::arca_dark(),
    }]
}
