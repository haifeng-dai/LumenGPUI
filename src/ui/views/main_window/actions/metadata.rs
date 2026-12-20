use crate::ui::components::{MetadataSelector, TagSelector};
use crate::ui::dialogs::literature_review::open_metadata_review;
use gpui::prelude::*;
use gpui::{Pixels, Point, Window, px, size};
use models::Literature;
use std::sync::Arc;

impl super::super::MainWindow {
    pub(crate) fn show_literature_compare(
        &mut self,
        original: Arc<Literature>,
        new_lit: Literature,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        open_metadata_review(
            self.app.clone(),
            cx.entity().downgrade(),
            vec![(original, new_lit)],
            window,
            cx,
        );
    }

    pub fn open_tag_selector(
        &mut self,
        current_tags: Vec<String>,
        on_select: impl Fn(String, &mut Window, &mut Context<TagSelector>) + Send + Sync + 'static,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.clone();
        let this_weak = cx.entity().downgrade();

        let selector = TagSelector::build(
            app,
            current_tags,
            position.y,
            window,
            cx,
            on_select,
            move |_window, cx| {
                let _ = this_weak.update(cx, |this, cx| {
                    this.tag_selector = None;
                    cx.notify();
                });
            },
        );
        self.tag_selector = Some((selector, position));
        cx.notify();
    }

    pub fn open_metadata_selector(
        &mut self,
        candidates: Vec<Arc<Literature>>,
        cx: &mut Context<Self>,
        on_select: impl Fn(&mut Self, Literature, &mut Window, &mut Context<Self>)
        + Send
        + Sync
        + 'static,
    ) {
        let app = self.app.clone();
        let this_weak = cx.entity().downgrade();
        let on_select = Arc::new(on_select);
        let size = size(px(660.0), px(580.0));

        self.open_modal_window(size, false, cx, move |_window, _cx| {
            MetadataSelector::new(app, candidates, move |result, window, cx| {
                if let Some(lit) = result
                    && let Some(this) = this_weak.upgrade()
                {
                    let on_select = on_select.clone();
                    this.update(cx, |this, cx| {
                        on_select(this, lit, window, cx);
                    });
                }
                window.remove_window();
            })
        });
    }

    pub fn open_citation_selector(
        &mut self,
        exclude_id: String,
        on_select: impl Fn(String, &mut Window, &mut Context<Self>) + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        let on_select = Arc::new(on_select);

        let candidates = {
            let data = self.data_store.read(cx);
            data.literatures
                .iter()
                .filter(|lit| lit.id != exclude_id)
                .cloned()
                .collect::<Vec<_>>()
        };

        self.open_metadata_selector(candidates, cx, move |_, lit: Literature, window, cx| {
            let on_select = on_select.clone();
            on_select(lit.id, window, cx);
        });
    }
}
