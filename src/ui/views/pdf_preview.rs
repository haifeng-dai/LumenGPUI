use crate::pdf::PdfReaderView;
use components::{IconName, add_drag_behavior};
use gpui::prelude::*;
use gpui::{Context, Entity, FocusHandle, Focusable, SharedString, Window, div, rems};
use gpui_component::{
    ActiveTheme, Sizable, button::Button, button::ButtonVariants, h_flex, v_flex,
};
use i18n::{I18nKey, t};
use models::Literature;
use services::app::MainApp;
use services::pdf::PdfService;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) struct PdfPreviewWindow {
    reader: Option<Entity<PdfReaderView>>,
    title: String,
    error: Option<String>,
}

impl PdfPreviewWindow {
    pub(crate) fn new(
        app: Arc<MainApp>,
        literature: Arc<Literature>,
        attachment_id: String,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = literature
            .attachments
            .iter()
            .find(|attachment| attachment.id == attachment_id)
            .map(|attachment| attachment.file_name.clone())
            .unwrap_or_else(|| {
                path.file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
            });
        let document_id = format!("{}::{attachment_id}", literature.id);

        let (reader, error) = match PdfService::new(path.clone()) {
            Ok((service, response_rx)) => {
                let delegate = Arc::new(crate::ui::views::main_window::AppPdfDelegate {
                    app,
                    literature_id: literature.id.clone(),
                    pdf: services::library::PdfPersistence::new(),
                });
                let reader = cx.new(|cx| {
                    let mut reader =
                        PdfReaderView::new(service, Some(delegate), document_id, path, cx);
                    reader.set_document_title(literature.title.clone());
                    reader.hide_toolbar = true;
                    reader.hide_sidebars = true;
                    reader.read_only_preview = true;
                    reader.is_left_sidebar_open = false;
                    reader.is_right_sidebar_open = false;
                    reader.auto_translate = false;
                    reader.annotation_state.selected_id = None;
                    reader.init_workers(response_rx, cx);
                    reader
                });

                let weak_reader = reader.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    if let Some(reader) = weak_reader.upgrade() {
                        let images = reader.update(cx, |reader, _| reader.drain_images_to_drop());
                        for image in images {
                            if let Err(error) = window.drop_image(image) {
                                log::error!("PDF preview texture release failed: {error}");
                            }
                        }
                    }
                    true
                });
                (Some(reader), None)
            }
            Err(error) => {
                log::error!("Could not open PDF preview {}: {error:#}", path.display());
                (None, Some(error.to_string()))
            }
        };

        Self {
            reader,
            title,
            error,
        }
    }
}

impl Render for PdfPreviewWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let drag_title = add_drag_behavior(
            h_flex()
                .id("pdf-preview-drag-title")
                .h_full()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(div().text_sm().truncate().child(self.title.clone())),
            window,
            cx,
        );

        v_flex()
            .size_full()
            .bg(theme.background)
            .child(
                h_flex()
                    .h(rems(2.5))
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .bg(theme.title_bar)
                    .child(drag_title)
                    .child(
                        Button::new("close-pdf-preview")
                            .ghost()
                            .icon(IconName::Close)
                            .small()
                            .label(t(
                                I18nKey::Close,
                                cx.global::<crate::app_state::config::ConfigStore>()
                                    .current_language(),
                            ))
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .when_some(self.reader.clone(), |this, reader| this.child(reader))
                    .when_some(self.error.clone(), |this, error| {
                        this.flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme.danger)
                            .child(SharedString::from(error))
                    }),
            )
    }
}

impl Focusable for PdfPreviewWindow {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.reader
            .as_ref()
            .map(|reader| reader.focus_handle(cx))
            .unwrap_or_else(|| cx.focus_handle())
    }
}
