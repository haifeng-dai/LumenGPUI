use components::IconName;
use components::{add_drag_behavior, labeled_input, muted_textarea_raw, selector_fill};
use gpui::prelude::*;
use gpui::{AppContext, Entity, FontWeight, SharedString, Window, div, px, rems};
#[cfg(not(windows))]
use gpui_component::InteractiveElementExt;
use gpui_component::{
    ActiveTheme, Icon, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState, Textarea, TextareaState},
    label::Label,
    scroll::ScrollableElement,
    v_flex,
};
use i18n::LiteratureTypeExt;
use i18n::{I18nKey, t};
use log::{debug, info};
use models::constructors::*;
use models::{Literature, LiteratureType, PublicationType};
use parser::normalize::*;
use services::app::MainApp;
use std::sync::Arc;

pub type LiteratureEditorCallback =
    Box<dyn Fn(Option<Literature>, &mut Window, &mut Context<LiteratureEditor>) + Send + Sync>;

fn entry_type_token(literature: &Literature) -> String {
    if let Some(publication) = literature.publication.as_ref() {
        return match publication.publication_type {
            PublicationType::Journal => "article",
            PublicationType::Conference => "inproceedings",
            PublicationType::Book => "incollection",
        }
        .into();
    }
    if let Some(data) = literature.bibtex_data.as_ref() {
        if data.entry_type.as_deref() == Some("misc")
            && let Some(kind @ ("preprint" | "webpage")) = data.legacy_type.as_deref()
        {
            return format!("legacy:{kind}");
        }
        if let Some(kind) = data.entry_type.as_ref() {
            return kind.clone();
        }
        if let Some(kind) = data.legacy_type.as_ref() {
            return format!("legacy:{kind}");
        }
    }
    format!("legacy:{}", literature.literature_type.as_str())
}

fn bibtex_field<'a>(literature: &'a Literature, name: &str) -> &'a str {
    literature
        .bibtex_data
        .as_ref()
        .and_then(|data| {
            data.fields
                .iter()
                .find(|(field, _)| field.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        })
        .unwrap_or("")
}

fn update_bibtex_field(data: &mut models::BibtexData, name: &str, value: &str) {
    let existing = data
        .fields
        .iter()
        .find(|(field, _)| field.eq_ignore_ascii_case(name))
        .map(|(field, value)| (field.clone(), value.clone()));
    let value = value.trim();
    if existing
        .as_ref()
        .map(|(_, value)| value.trim())
        .unwrap_or("")
        == value
    {
        return;
    }
    data.fields
        .retain(|field, _| !field.eq_ignore_ascii_case(name));
    if !value.is_empty() {
        data.fields.insert(
            existing
                .map(|(field, _)| field)
                .unwrap_or_else(|| name.into()),
            value.into(),
        );
    }
}

fn update_entry_type(literature: &mut Literature, selected: &str) {
    if entry_type_token(literature) == selected {
        return;
    }
    let data = literature.bibtex_data.get_or_insert_with(|| {
        models::BibtexData::from_legacy_type(literature.literature_type.as_str())
    });
    if let Some(kind) = selected.strip_prefix("legacy:") {
        let replacement = models::BibtexData::from_legacy_type(kind);
        data.entry_type = replacement.entry_type;
        data.legacy_type = replacement.legacy_type;
        data.type_certainty = replacement.type_certainty;
    } else {
        data.entry_type = Some(selected.to_owned());
        data.legacy_type = None;
        data.type_certainty = Some("user".into());
    }
    literature.literature_type = data.legacy_projection();
}

/// 文献编辑器组件 (用于手动添加、编辑及导入核对)
pub struct LiteratureEditor {
    app: Arc<MainApp>,
    literature: Literature,
    selected_entry_type: String,
    title_input: Entity<InputState>,
    authors_input: Entity<InputState>,
    journal_input: Entity<InputState>,
    abbreviation_input: Entity<InputState>,
    year_input: Entity<InputState>,
    month_input: Entity<InputState>,
    day_input: Entity<InputState>,
    volume_input: Entity<InputState>,
    issue_input: Entity<InputState>,
    pages_input: Entity<InputState>,
    doi_input: Entity<InputState>,
    arxiv_id_input: Entity<InputState>,
    url_input: Entity<InputState>,
    publisher_input: Entity<InputState>,
    chapter_input: Entity<InputState>,
    school_input: Entity<InputState>,
    institution_input: Entity<InputState>,
    bibtex_note_input: Entity<InputState>,
    abstract_input: Entity<TextareaState>,
    notes_input: Entity<TextareaState>,
    // 回调函数：当完成时调用 (Some(literature) 表示确认修改，None 表示取消)
    on_complete: LiteratureEditorCallback,
}

impl LiteratureEditor {
    pub fn new(
        app: Arc<MainApp>,
        literature: Literature,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_complete: impl Fn(Option<Literature>, &mut Window, &mut Context<Self>)
        + Send
        + Sync
        + 'static,
    ) -> Self {
        debug!(
            "EDITOR_NEW: 构造 LiteratureEditor (title='{}')",
            literature.title
        );
        let lang = app.current_language();

        // 创建所有输入框并填充初始数据
        let title_input =
            Self::create_input(&literature.title, t(I18nKey::Title, lang), window, cx);

        let authors_str = literature
            .authors
            .iter()
            .map(author_full_name)
            .collect::<Vec<_>>()
            .join(", ");
        let authors_input = Self::create_input(
            &authors_str,
            t(I18nKey::AuthorPlaceholder, lang),
            window,
            cx,
        );

        let journal_input = Self::create_input(
            &literature
                .publication
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            t(I18nKey::JournalPlaceholder, lang),
            window,
            cx,
        );
        let abbreviation_input = Self::create_input(
            literature
                .publication
                .as_ref()
                .and_then(|p| p.abbreviation.as_deref())
                .unwrap_or_default(),
            t(I18nKey::PublicationGenericAbbreviation, lang),
            window,
            cx,
        );
        let year_input = Self::create_input(
            &literature.year.map(|y| y.to_string()).unwrap_or_default(),
            t(I18nKey::Year, lang),
            window,
            cx,
        );
        let month_input = Self::create_input(
            &literature.month.map(|m| m.to_string()).unwrap_or_default(),
            t(I18nKey::Month, lang),
            window,
            cx,
        );
        let day_input = Self::create_input(
            &literature.day.map(|d| d.to_string()).unwrap_or_default(),
            t(I18nKey::Day, lang),
            window,
            cx,
        );
        let volume_input = Self::create_input(
            literature.volume.as_deref().unwrap_or(""),
            t(I18nKey::Volume, lang),
            window,
            cx,
        );
        let issue_input = Self::create_input(
            literature.issue.as_deref().unwrap_or(""),
            t(I18nKey::Issue, lang),
            window,
            cx,
        );
        let pages_input = Self::create_input(
            literature.pages.as_deref().unwrap_or(""),
            t(I18nKey::Pages, lang),
            window,
            cx,
        );
        let doi_input =
            Self::create_input(literature.doi.as_deref().unwrap_or(""), "DOI", window, cx);
        let arxiv_id_input = Self::create_input(
            literature.arxiv_id.as_deref().unwrap_or(""),
            "arXiv ID",
            window,
            cx,
        );
        let url_input =
            Self::create_input(literature.url.as_deref().unwrap_or(""), "URL", window, cx);
        let publisher_input = Self::create_input(
            literature.publisher().map(String::as_str).unwrap_or(""),
            t(I18nKey::Publisher, lang),
            window,
            cx,
        );
        let chapter_input = Self::create_input(
            bibtex_field(&literature, "chapter"),
            t(I18nKey::BibtexChapter, lang),
            window,
            cx,
        );
        let school_input = Self::create_input(
            bibtex_field(&literature, "school"),
            t(I18nKey::BibtexSchool, lang),
            window,
            cx,
        );
        let institution_input = Self::create_input(
            bibtex_field(&literature, "institution"),
            t(I18nKey::BibtexInstitution, lang),
            window,
            cx,
        );
        let bibtex_note_input = Self::create_input(
            bibtex_field(&literature, "note"),
            t(I18nKey::BibtexNote, lang),
            window,
            cx,
        );
        for input in [
            &title_input,
            &authors_input,
            &journal_input,
            &year_input,
            &pages_input,
            &publisher_input,
            &chapter_input,
            &school_input,
            &institution_input,
            &bibtex_note_input,
        ] {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        let abstract_input = Self::create_textarea(
            literature.abstract_text.as_deref().unwrap_or(""),
            t(I18nKey::Abstract, lang),
            window,
            cx,
        );
        let notes_initial = app
            .db
            .list_notes(&literature.id)
            .ok()
            .and_then(|notes| notes.into_iter().next().map(|n| n.content))
            .unwrap_or_default();
        let notes_input =
            Self::create_textarea(&notes_initial, t(I18nKey::Notes, lang), window, cx);

        debug!("EDITOR_NEW: 提交 Self (title='{}')", literature.title);
        Self {
            app,
            literature: literature.clone(),
            selected_entry_type: entry_type_token(&literature),
            title_input,
            authors_input,
            journal_input,
            abbreviation_input,
            year_input,
            month_input,
            day_input,
            volume_input,
            issue_input,
            pages_input,
            doi_input,
            arxiv_id_input,
            url_input,
            publisher_input,
            chapter_input,
            school_input,
            institution_input,
            bibtex_note_input,
            abstract_input,
            notes_input,
            on_complete: Box::new(on_complete),
        }
    }

    /// 辅助方法：创建并初始化输入框
    fn create_input(
        initial_value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let initial_value: SharedString = initial_value.to_string().into();
        let placeholder: SharedString = placeholder.to_string().into();
        cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial_value)
        })
    }

    /// 辅助方法：创建并初始化多行文本域
    fn create_textarea(
        initial_value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let initial_value: SharedString = initial_value.to_string().into();
        let placeholder: SharedString = placeholder.to_string().into();
        cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial_value)
                .rows(5)
        })
    }

    fn handle_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        info!("编辑器: 用户点击保存，正在提取表单数据...");
        let mut lit = self.literature.clone();

        // 更新文献类型
        update_entry_type(&mut lit, &self.selected_entry_type);

        lit.title = self.title_input.read(cx).text().to_string();
        // 更新 publication 字段
        let journal_text = self.journal_input.read(cx).text().to_string();
        let abbreviation_text = self.abbreviation_input.read(cx).text().to_string();
        if journal_text.is_empty() {
            if lit
                .publication
                .as_ref()
                .is_some_and(|publication| !publication.name.is_empty())
            {
                lit.publication = None;
            }
        } else {
            let existing_type = lit.publication.as_ref().map(|p| p.publication_type.clone());
            let pub_type = if entry_type_token(&self.literature) == self.selected_entry_type
                && existing_type.is_some()
            {
                existing_type
            } else {
                i18n::literature_type::publication_type_for_entry(&self.selected_entry_type)
                    .or(existing_type)
            };
            if let Some(pub_type) = pub_type {
                let old_abbreviation = lit
                    .publication
                    .as_ref()
                    .and_then(|p| p.abbreviation.clone())
                    .filter(|a| !a.trim().is_empty());
                let mut new_pub = lit
                    .publication
                    .as_ref()
                    .filter(|publication| publication.name == journal_text)
                    .cloned()
                    .unwrap_or_else(|| create_publication(journal_text, pub_type.clone()));
                new_pub.publication_type = pub_type;
                // 用户手动填写的缩写优先；留空则保留原有值；均无则由保存时的自动填充兜底
                let same_publication = lit
                    .publication
                    .as_ref()
                    .is_some_and(|publication| publication.id == new_pub.id);
                if !abbreviation_text.trim().is_empty()
                    && (same_publication
                        || old_abbreviation.as_deref() != Some(abbreviation_text.as_str()))
                {
                    new_pub.abbreviation = Some(abbreviation_text);
                } else if same_publication {
                    new_pub.abbreviation = old_abbreviation;
                }
                lit.publication = Some(new_pub);
            }
        }
        let optional_text = |value: String| (!value.trim().is_empty()).then_some(value);
        lit.volume = optional_text(self.volume_input.read(cx).text().to_string());
        lit.issue = optional_text(self.issue_input.read(cx).text().to_string());
        lit.pages = optional_text(self.pages_input.read(cx).text().to_string());
        lit.doi = optional_text(self.doi_input.read(cx).text().to_string());
        lit.arxiv_id = optional_text(self.arxiv_id_input.read(cx).text().to_string());
        lit.url = optional_text(self.url_input.read(cx).text().to_string());

        let publisher_text = self.publisher_input.read(cx).text().to_string();
        let legacy_type = lit.literature_type.as_str();
        let data = lit
            .bibtex_data
            .get_or_insert_with(|| models::BibtexData::from_legacy_type(legacy_type));
        update_bibtex_field(data, "publisher", &publisher_text);
        for (name, input) in [
            ("chapter", &self.chapter_input),
            ("school", &self.school_input),
            ("institution", &self.institution_input),
            ("note", &self.bibtex_note_input),
        ] {
            update_bibtex_field(data, name, &input.read(cx).text().to_string());
        }

        // 自动规范化 arXiv 标识符
        sanitize_arxiv_identifiers(&mut lit);

        lit.abstract_text = optional_text(self.abstract_input.read(cx).text().to_string());

        let year_text = self.year_input.read(cx).text().to_string();
        if year_text.trim().is_empty() {
            lit.year = None;
        } else if let Ok(year) = year_text.parse::<i32>() {
            lit.year = Some(year);
        }

        let month_text = self.month_input.read(cx).text().to_string();
        if month_text.trim().is_empty() {
            lit.month = None;
        } else if let Ok(month) = month_text.parse::<i32>() {
            lit.month = Some(month);
        }

        let day_text = self.day_input.read(cx).text().to_string();
        if day_text.trim().is_empty() {
            lit.day = None;
        } else if let Ok(day) = day_text.parse::<i32>() {
            lit.day = Some(day);
        }

        // 解析作者
        let authors_text = self.authors_input.read(cx).text().to_string();
        let original_authors = self
            .literature
            .authors
            .iter()
            .map(author_full_name)
            .collect::<Vec<_>>()
            .join(", ");
        if authors_text != original_authors {
            lit.authors = parse_author_list(&authors_text);
        }

        let notes_content = self.notes_input.read(cx).text().to_string();
        if !notes_content.is_empty() {
            let existing = self
                .app
                .literature_service
                .list_notes(&self.app.db, &lit.id);
            if let Some(first) = existing.into_iter().next() {
                let _ = self.app.literature_service.update_note(
                    &self.app.db,
                    &first.id,
                    None,
                    Some(&notes_content),
                );
            } else {
                if let Some(new_id) =
                    self.app
                        .literature_service
                        .create_note(&self.app.db, &lit.id, "笔记")
                {
                    let _ = self.app.literature_service.update_note(
                        &self.app.db,
                        &new_id,
                        None,
                        Some(&notes_content),
                    );
                }
            }
        }

        info!(
            "编辑器: 数据提取完成，标题: '{}', 作者数: {}",
            lit.title,
            lit.authors.len()
        );
        (self.on_complete)(Some(lit), window, cx);
    }

    fn handle_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.on_complete)(None, window, cx);
    }

    fn missing_required_fields(&self, lang: i18n::Language, cx: &gpui::App) -> Vec<String> {
        let kind = self
            .selected_entry_type
            .strip_prefix("legacy:")
            .and_then(|value| models::BibtexData::from_legacy_type(value).entry_type)
            .unwrap_or_else(|| self.selected_entry_type.clone());
        let filled =
            |input: &Entity<InputState>| !input.read(cx).text().to_string().trim().is_empty();
        let has_editors = self
            .literature
            .bibtex_data
            .as_ref()
            .is_some_and(|data| !data.editors.is_empty());
        let mut missing = Vec::new();
        let mut require = |present: bool, label: &str| {
            if !present {
                missing.push(label.to_owned());
            }
        };
        if matches!(
            kind.as_str(),
            "article"
                | "book"
                | "booklet"
                | "inbook"
                | "incollection"
                | "inproceedings"
                | "manual"
                | "mastersthesis"
                | "phdthesis"
                | "proceedings"
                | "techreport"
                | "unpublished"
        ) {
            require(filled(&self.title_input), t(I18nKey::Title, lang));
        }
        if matches!(kind.as_str(), "book" | "inbook") {
            require(
                filled(&self.authors_input) || has_editors,
                t(I18nKey::Authors, lang),
            );
        } else if matches!(
            kind.as_str(),
            "article"
                | "incollection"
                | "inproceedings"
                | "mastersthesis"
                | "phdthesis"
                | "techreport"
                | "unpublished"
        ) {
            require(filled(&self.authors_input), t(I18nKey::Authors, lang));
        }
        if matches!(kind.as_str(), "article" | "incollection" | "inproceedings") {
            require(filled(&self.journal_input), t(I18nKey::Publication, lang));
        }
        if matches!(
            kind.as_str(),
            "article"
                | "book"
                | "inbook"
                | "incollection"
                | "inproceedings"
                | "mastersthesis"
                | "phdthesis"
                | "proceedings"
                | "techreport"
        ) {
            require(filled(&self.year_input), t(I18nKey::Year, lang));
        }
        if matches!(kind.as_str(), "book" | "inbook" | "incollection") {
            require(filled(&self.publisher_input), t(I18nKey::Publisher, lang));
        }
        if kind == "inbook" {
            require(
                filled(&self.chapter_input) || filled(&self.pages_input),
                &format!(
                    "{} / {}",
                    t(I18nKey::BibtexChapter, lang),
                    t(I18nKey::Pages, lang)
                ),
            );
        }
        if matches!(kind.as_str(), "mastersthesis" | "phdthesis") {
            require(filled(&self.school_input), t(I18nKey::BibtexSchool, lang));
        }
        if kind == "techreport" {
            require(
                filled(&self.institution_input),
                t(I18nKey::BibtexInstitution, lang),
            );
        }
        if kind == "unpublished" {
            require(
                filled(&self.bibtex_note_input),
                t(I18nKey::BibtexNote, lang),
            );
        }
        missing
    }
}

impl Render for LiteratureEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        debug!(
            "EDITOR_RENDER: 渲染 LiteratureEditor (title='{}')",
            self.literature.title
        );
        let lang = self.app.current_language();
        let missing = self.missing_required_fields(lang, cx);

        div()
            .size_full()
            .bg(cx.theme().background)
            .flex()
            .flex_col()
            .relative()
            .overflow_hidden()
            // 拖拽层：绝对定位覆盖在顶部，不占布局空间
            .child({
                let drag = div()
                    .id("editor-drag-area")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(rems(2.2));

                #[cfg(not(windows))]
                let drag = drag.on_double_click(|_, window, _| window.remove_window());

                add_drag_behavior(drag, _window, cx)
            })
            // 标题和按钮行
            .child(
                h_flex()
                    .w_full()
                    .px_6()
                    .pt_4()
                    .justify_between()
                    .items_center()
                    .mb_4()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child(t(I18nKey::LiteratureEditor, lang)),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("cancel-edit")
                                    .child(Icon::new(IconName::Close).size(rems(0.875)))
                                    .ghost()
                                    .small()
                                    .h(px(26.))
                                    .w(px(26.))
                                    .px(px(6.))
                                    .occlude()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_cancel(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("save-edit")
                                    .child(Icon::new(IconName::Check).size(rems(0.875)))
                                    .primary()
                                    .small()
                                    .h(px(26.))
                                    .w(px(26.))
                                    .px(px(6.))
                                    .occlude()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_save(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_grow(1.0)
                    .px_6()
                    .pb_6()
                    .min_h(rems(0.0)) // 关键：允许 flex 子项缩小到 0，从而触发内容溢出滚动
                    .overflow_y_scrollbar() // 启用纵向滚动
                    .pr_4() // 增加右侧间距，防止滚动条遮挡内容
                    .child(
                        v_flex()
                            .gap_4()
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(t(I18nKey::Type, lang)),
                                    )
                                    .child({
                                        let lang = self.app.current_language();
                                        let mut type_options: Vec<(SharedString, SharedString)> = [
                                            "article",
                                            "book",
                                            "booklet",
                                            "inbook",
                                            "incollection",
                                            "inproceedings",
                                            "manual",
                                            "mastersthesis",
                                            "phdthesis",
                                            "misc",
                                            "proceedings",
                                            "techreport",
                                            "unpublished",
                                        ]
                                        .into_iter()
                                        .map(|kind| {
                                            (
                                                kind.into(),
                                                i18n::literature_type::bibtex_entry_type_label(
                                                    kind, lang,
                                                )
                                                .into(),
                                            )
                                        })
                                        .collect();
                                        for kind in [
                                            LiteratureType::Thesis,
                                            LiteratureType::Preprint,
                                            LiteratureType::Webpage,
                                            LiteratureType::Other,
                                        ] {
                                            let label = t(kind.i18n_key(), lang).to_owned();
                                            type_options.push((
                                                format!("legacy:{}", kind.as_str()).into(),
                                                label.into(),
                                            ));
                                        }
                                        if !type_options.iter().any(|(value, _)| {
                                            value.as_ref() == self.selected_entry_type
                                        }) {
                                            let label = if let Some(legacy) =
                                                self.selected_entry_type.strip_prefix("legacy:")
                                            {
                                                LiteratureType::from_str(legacy)
                                                    .map(|kind| t(kind.i18n_key(), lang).to_owned())
                                                    .unwrap_or_else(|| legacy.to_owned())
                                            } else {
                                                i18n::literature_type::bibtex_entry_type_label(
                                                    &self.selected_entry_type,
                                                    lang,
                                                )
                                            };
                                            type_options.push((
                                                self.selected_entry_type.clone().into(),
                                                label.into(),
                                            ));
                                        }
                                        let current: SharedString =
                                            self.selected_entry_type.clone().into();
                                        let weak = cx.entity().downgrade();
                                        h_flex().w_full().child(selector_fill(
                                            "literature-type-selector",
                                            type_options,
                                            current,
                                            false,
                                            move |v, _, cx| {
                                                if let Some(this) = weak.upgrade() {
                                                    this.update(cx, |this, cx| {
                                                        this.selected_entry_type = v.to_string();
                                                        cx.notify();
                                                    });
                                                }
                                            },
                                        ))
                                    }),
                            )
                            .when(!missing.is_empty(), |view| {
                                view.child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!(
                                            "{}: {}",
                                            t(I18nKey::BibtexMissingFields, lang),
                                            missing.join(", ")
                                        )),
                                )
                            })
                            .child(labeled_input(
                                t(I18nKey::Title, lang),
                                &self.title_input,
                                cx,
                            ))
                            .child(labeled_input(
                                t(I18nKey::Authors, lang),
                                &self.authors_input,
                                cx,
                            ))
                            .when(
                                i18n::literature_type::publication_type_for_entry(&self.selected_entry_type).is_some()
                                    || self.literature.publication.is_some(),
                                |view| {
                                    let kind = i18n::literature_type::publication_type_for_entry(&self.selected_entry_type);
                                    let kind = kind.as_ref().filter(|kind| {
                                        self.literature.publication.as_ref().is_none_or(|p| &p.publication_type == *kind)
                                            || entry_type_token(&self.literature) != self.selected_entry_type
                                    });
                                    view.child(labeled_input(
                                        t(i18n::literature_type::publication_name_key(kind), lang),
                                        &self.journal_input,
                                        cx,
                                    )).when(
                                        kind != Some(&PublicationType::Book)
                                            || self.literature.publication.as_ref().and_then(|p| p.abbreviation.as_ref()).is_some_and(|s| !s.trim().is_empty()),
                                        |view| view.child(labeled_input(
                                            t(i18n::literature_type::publication_abbreviation_key(kind), lang),
                                            &self.abbreviation_input,
                                            cx,
                                        )),
                                    )
                                },
                            )
                            .child(
                                v_flex()
                                    .gap_3()
                                    // 第一行：日期组（年/月/日）
                                    .child(
                                        h_flex()
                                            .gap_4()
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Year, lang),
                                                &self.year_input,
                                                cx,
                                            )))
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Month, lang),
                                                &self.month_input,
                                                cx,
                                            )))
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Day, lang),
                                                &self.day_input,
                                                cx,
                                            ))),
                                    )
                                    // 第二行：出版定位组（卷/期/页码）
                                    .child(
                                        h_flex()
                                            .gap_4()
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Volume, lang),
                                                &self.volume_input,
                                                cx,
                                            )))
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Issue, lang),
                                                &self.issue_input,
                                                cx,
                                            )))
                                            .child(div().flex_1().min_w_0().child(labeled_input(
                                                t(I18nKey::Pages, lang),
                                                &self.pages_input,
                                                cx,
                                            ))),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_4()
                                    .child(div().flex_grow(1.0).child(labeled_input(
                                        "DOI",
                                        &self.doi_input,
                                        cx,
                                    )))
                                    .child(div().flex_grow(1.0).child(labeled_input(
                                        "arXiv ID",
                                        &self.arxiv_id_input,
                                        cx,
                                    ))),
                            )
                            .child(h_flex().gap_4().child(
                                div().flex_grow(1.0).child(labeled_input(
                                    "URL",
                                    &self.url_input,
                                    cx,
                                )),
                            ))
                            .child(labeled_input(
                                t(I18nKey::Publisher, lang),
                                &self.publisher_input,
                                cx,
                            ))
                            .when(
                                matches!(
                                    self.selected_entry_type.as_str(),
                                    "inbook" | "incollection"
                                ),
                                |view| {
                                    view.child(labeled_input(
                                        t(I18nKey::BibtexChapter, lang),
                                        &self.chapter_input,
                                        cx,
                                    ))
                                },
                            )
                            .when(
                                matches!(
                                    self.selected_entry_type.as_str(),
                                    "mastersthesis" | "phdthesis" | "legacy:thesis"
                                ),
                                |view| {
                                    view.child(labeled_input(
                                        t(I18nKey::BibtexSchool, lang),
                                        &self.school_input,
                                        cx,
                                    ))
                                },
                            )
                            .when(
                                matches!(
                                    self.selected_entry_type.as_str(),
                                    "techreport" | "legacy:technical_report"
                                ),
                                |view| {
                                    view.child(labeled_input(
                                        t(I18nKey::BibtexInstitution, lang),
                                        &self.institution_input,
                                        cx,
                                    ))
                                },
                            )
                            .child(labeled_input(
                                t(I18nKey::BibtexNote, lang),
                                &self.bibtex_note_input,
                                cx,
                            ))
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(Label::new(t(I18nKey::Abstract, lang)).text_sm())
                                    .child(muted_textarea_raw(
                                        Textarea::new(&self.abstract_input).h(rems(7.5)),
                                        cx.theme(),
                                    )),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_token_keeps_exact_and_unresolved_types() {
        let mut literature = create_literature("work", "Title", LiteratureType::Thesis);
        assert_eq!(entry_type_token(&literature), "legacy:thesis");
        let mut data = models::BibtexData::from_legacy_type("thesis");
        data.entry_type = Some("mastersthesis".into());
        literature.bibtex_data = Some(data);
        assert_eq!(entry_type_token(&literature), "mastersthesis");
        literature.bibtex_data.as_mut().unwrap().entry_type = Some("customType".into());
        assert_eq!(entry_type_token(&literature), "customType");
    }

    #[test]
    fn editing_one_bibtex_field_preserves_other_fields_and_source() {
        let mut data = models::BibtexData::from_legacy_type("conference");
        data.fields.insert("Note".into(), "Original".into());
        data.fields.insert("chapter".into(), "3".into());
        data.source = Some(models::BibtexSource {
            original_booktitle: Some("Full title".into()),
            ..Default::default()
        });
        update_bibtex_field(&mut data, "note", "Updated");
        assert_eq!(data.fields["Note"], "Updated");
        assert_eq!(data.fields["chapter"], "3");
        assert_eq!(
            data.source.unwrap().original_booktitle.as_deref(),
            Some("Full title")
        );
    }

    #[test]
    fn switching_type_preserves_bibtex_values_after_database_save() {
        let db = std::sync::Arc::new(database::Database::new(":memory:").unwrap());
        let service = services::library::LiteratureService::new();
        let item = parser::BibTeXParser::parse(r#"@inproceedings{k,title={Paper},editor={{Society}},booktitle={Proceedings of the 42nd Test Conference},year={2025},note={Keep},custom={Extra}}"#).unwrap().remove(0);
        service
            .save_literature(db.clone(), std::sync::Arc::new(|| {}), item.clone())
            .unwrap();
        let mut item = db.get_literature(&item.id).unwrap().unwrap();
        update_entry_type(&mut item, "phdthesis");
        service
            .save_literature(db.clone(), std::sync::Arc::new(|| {}), item.clone())
            .unwrap();
        let saved = db.get_literature(&item.id).unwrap().unwrap();
        let data = saved.bibtex_data.unwrap();
        assert_eq!(saved.literature_type, LiteratureType::Thesis);
        assert_eq!(data.entry_type.as_deref(), Some("phdthesis"));
        assert_eq!(data.fields["note"], "Keep");
        assert_eq!(data.unknown_fields["custom"].value, "Extra");
        assert_eq!(data.editors.len(), 1);
        assert_eq!(
            data.source.unwrap().original_booktitle.as_deref(),
            Some("Proceedings of the 42nd Test Conference")
        );
    }
}
