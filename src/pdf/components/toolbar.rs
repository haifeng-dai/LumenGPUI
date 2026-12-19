use crate::pdf::PdfReaderView;
use crate::pdf::types::{PageColorMode, TOOLBAR_HEIGHT_REMS, TranslationResult};
use components::IconName;
use gpui::prelude::*;
use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Point, Styled, Window,
    WindowControlArea, div, px, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Selectable, h_flex, label::Label};
use i18n::Language;
use services::pdf::AnnotationTool;

const ZOOM_PRESETS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];

fn fit_menu_labels(lang: Language) -> (&'static str, &'static str) {
    match lang {
        Language::ZhCn => ("适应宽度", "适应高度"),
        Language::ZhTw => ("適應寬度", "適應高度"),
        Language::Ja => ("幅に合わせる", "高さに合わせる"),
        Language::Ko => ("너비 맞춤", "높이 맞춤"),
        _ => ("Fit Width", "Fit Height"),
    }
}

impl PdfReaderView {
    pub(crate) fn render_toolbar(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = cx.theme();
        let background = t.background;

        h_flex()
            .w_full()
            .h(rems(TOOLBAR_HEIGHT_REMS))
            .px_4()
            .gap_2()
            .bg(background)
            .border_b_1()
            .border_color(t.border)
            .items_center()
            // ─── 1. 左侧组：侧栏开关 + 三个阅读背景色按钮 ───
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        Button::new("sidebar-toggle")
                            .ghost()
                            .icon(IconName::Sidebar)
                            .h(rems(1.4))
                            .w(rems(1.4))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.is_left_sidebar_open = !this.is_left_sidebar_open;
                                this.apply_auto_fit(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(self.render_color_dot(PageColorMode::White, cx))
                            .child(self.render_color_dot(PageColorMode::Sepia, cx))
                            .child(self.render_color_dot(PageColorMode::EyeProtect, cx)),
                    ),
            )
            .child(
                // 弹性占位符 1 (左-中)
                div()
                    .flex_grow(1.0)
                    .h_full()
                    .occlude()
                    .window_control_area(WindowControlArea::Drag),
            )
            // ─── 2. 正中间组：历史后退/前进、缩放控件、矩形标注、图钉 ───
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(
                        Button::new("pdf-link-back")
                            .ghost()
                            .icon(IconName::Undo)
                            .h(rems(1.4))
                            .w(rems(1.4))
                            .disabled(self.link_navigation_history.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go_back_from_internal_link(cx);
                            })),
                    )
                    .child(
                        Button::new("pdf-link-forward")
                            .ghost()
                            .icon(IconName::Redo)
                            .h(rems(1.4))
                            .w(rems(1.4))
                            .disabled(self.link_navigation_forward.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go_forward_from_internal_link(cx);
                            })),
                    )
                    .child(self.render_zoom_controls(cx))
                    .child(
                        Button::new("tool-rectangle")
                            .ghost()
                            .icon(IconName::Square)
                            .h(rems(1.4))
                            .w(rems(1.4))
                            .when(
                                matches!(
                                    self.annotation_state.active_tool,
                                    AnnotationTool::Rectangle(_)
                                ),
                                |b| b.selected(true),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if matches!(
                                    this.annotation_state.active_tool,
                                    AnnotationTool::Rectangle(_)
                                ) {
                                    this.annotation_state.active_tool = AnnotationTool::Select;
                                } else {
                                    this.annotation_state.active_tool = AnnotationTool::Rectangle(
                                        this.annotation_state.last_highlight_color,
                                    );
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("tool-pin")
                            .ghost()
                            .icon(IconName::Pin)
                            .h(rems(1.4))
                            .w(rems(1.4))
                            .when(
                                self.annotation_state.active_tool == AnnotationTool::Pin,
                                |b| b.selected(true),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.annotation_state.active_tool == AnnotationTool::Pin {
                                    this.annotation_state.active_tool = AnnotationTool::Select;
                                } else {
                                    this.annotation_state.active_tool = AnnotationTool::Pin;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(
                // 弹性占位符 2 (中-右)
                div()
                    .flex_grow(1.0)
                    .h_full()
                    .occlude()
                    .window_control_area(WindowControlArea::Drag),
            )
            // ─── 3. 右侧组：仅保留右侧栏开关 ───
            .child(
                Button::new("right-sidebar-toggle")
                    .ghost()
                    .icon(IconName::PanelRight)
                    .h(rems(1.5))
                    .w(rems(1.5))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.is_right_sidebar_open = !this.is_right_sidebar_open;
                        this.apply_auto_fit(window, cx);
                        if this.is_right_sidebar_open
                            && let Some(text) = this.selected_text.clone()
                        {
                            if this.auto_translate {
                                this.translate_text(text, false, cx);
                            } else {
                                this.translation_result = Some(TranslationResult {
                                    original: text.clone(),
                                    translated: None,
                                    is_loading: false,
                                    error: None,
                                });
                                cx.notify();
                            }
                        }
                        cx.notify();
                    })),
            )
    }

    fn render_zoom_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_0()
            .items_center()
            .bg(cx.theme().muted)
            .rounded_md()
            .px_1()
            .child(
                Button::new("zoom-out")
                    .ghost()
                    .icon(IconName::ZoomOut)
                    .h(rems(1.3))
                    .w(rems(1.3))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_out(cx))),
            )
            .child(
                div()
                    .id("zoom-preset-trigger")
                    .w(px(56.0))
                    .cursor_pointer()
                    .rounded_sm()
                    .hover(|s| s.bg(cx.theme().background))
                    .child(
                        Label::new(format!("{:.0}%", self.zoom_level * 100.0))
                            .text_xs()
                            .text_center()
                            .font_weight(gpui::FontWeight::MEDIUM),
                    )
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if this.zoom_menu.is_some() {
                            this.zoom_menu = None;
                            cx.notify();
                            return;
                        }
                        let toolbar_h = rems(TOOLBAR_HEIGHT_REMS).to_pixels(window.rem_size());
                        let pos = Point::new(event.position().x - px(40.0), toolbar_h);
                        let menu = this.build_zoom_menu(window, cx);
                        this.zoom_menu = Some((pos, menu));
                        cx.notify();
                    })),
            )
            .child(
                Button::new("zoom-in")
                    .ghost()
                    .icon(IconName::ZoomIn)
                    .h(rems(1.3))
                    .w(rems(1.3))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_in(cx))),
            )
    }

    fn build_zoom_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<PopupMenu> {
        let weak_self = cx.weak_entity();
        let current_zoom = self.zoom_level;
        let (fit_w_label, fit_h_label) = fit_menu_labels(self.language);
        let app: &mut App = cx;
        PopupMenu::build(window, app, move |mut menu, _, _| {
            let w1 = weak_self.clone();
            menu = menu.item(
                PopupMenuItem::new(fit_w_label).on_click(move |_, window, cx| {
                    if let Some(this) = w1.upgrade() {
                        this.update(cx, |this, cx| {
                            this.zoom_menu = None;
                            this.reset_zoom(window, cx);
                        });
                    }
                }),
            );
            let w2 = weak_self.clone();
            menu = menu.item(
                PopupMenuItem::new(fit_h_label).on_click(move |_, window, cx| {
                    if let Some(this) = w2.upgrade() {
                        this.update(cx, |this, cx| {
                            this.zoom_menu = None;
                            this.fit_height(window, cx);
                        });
                    }
                }),
            );
            menu = menu.separator();
            for preset in ZOOM_PRESETS {
                let w = weak_self.clone();
                let checked = (current_zoom - preset).abs() < 0.005;
                menu = menu.item(
                    PopupMenuItem::new(format!("{:.0}%", preset * 100.0))
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = w.upgrade() {
                                this.update(cx, |this, cx| {
                                    this.zoom_menu = None;
                                    this.fit_to_width_mode = false;
                                    this.set_zoom(preset, cx);
                                });
                            }
                        }),
                );
            }
            menu
        })
    }

    fn render_color_dot(&self, mode: PageColorMode, cx: &mut Context<Self>) -> impl IntoElement {
        let id_str = match mode {
            PageColorMode::White => "page-color-white",
            PageColorMode::Sepia => "page-color-sepia",
            PageColorMode::EyeProtect => "page-color-eye",
        };
        let is_active = self.page_color_mode == mode;
        let active_border = cx.theme().foreground;

        div()
            .id(id_str)
            .size(rems(1.125))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(is_active, |this| {
                this.border_2().border_color(active_border)
            })
            .child(
                div()
                    .size(rems(0.75))
                    .rounded_full()
                    .bg(mode.bg_color())
                    .border_1()
                    .border_color(cx.theme().border),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_page_color_mode(mode, cx);
            }))
    }
}
