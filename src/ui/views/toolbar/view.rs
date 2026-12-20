use crate::app_state::data::DataStore;
use crate::ui::{components::FetchMode, views::main_window::Cancel};
use components::IconName;
use gpui::{Entity, EventEmitter, MouseButton, Pixels, Window, div, prelude::*, rems};
use gpui_component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use i18n::{I18nKey, t};
use services::{
    app::MainApp,
    query::data::{AppViewMode, FeedSortField, SortField, SortOrder},
};
use std::sync::Arc;

/// 工具栏事件
#[derive(Clone)]
pub enum ToolbarEvent {
    /// 搜索文本改变
    Search(AppViewMode, String),
    /// 打开手动添加对话框
    OpenManualAdd,
    /// 打开抓取对话框
    OpenFetch(FetchMode),
    /// 运行重复项检测
    RunDuplicateDetection,
    /// 排序方式改变
    SortChanged(SortField, SortOrder),
    /// 订阅文章排序方式改变
    FeedSortChanged(FeedSortField, SortOrder),
    /// 打开添加订阅对话框（订阅视图下的加号按钮，与右键菜单行为一致）
    AddSubscription,
}

impl EventEmitter<ToolbarEvent> for ToolbarView {}

/// 顶部工具栏视图
pub struct ToolbarView {
    /// 应用控制器
    pub app: Arc<MainApp>,
    pub data_store: Entity<DataStore>,
    /// 搜索输入状态
    search_input: Entity<InputState>,
    subscription_search_input: Entity<InputState>,
}

impl ToolbarView {
    pub fn new(
        app: Arc<MainApp>,
        data_store: Entity<DataStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lang = app.current_language();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(I18nKey::SearchBoxPlaceholder, lang))
        });
        let subscription_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(I18nKey::SearchBoxPlaceholder, lang))
        });

        // 订阅搜索输入事件
        cx.subscribe(
            &search_input,
            |_, input_state: Entity<InputState>, event, cx| {
                if let InputEvent::Change = event {
                    let query = input_state.read(cx).text().to_string();
                    cx.emit(ToolbarEvent::Search(AppViewMode::Library, query));
                }
            },
        )
        .detach();

        cx.subscribe(
            &subscription_search_input,
            |_, input_state: Entity<InputState>, event, cx| {
                if let InputEvent::Change = event {
                    cx.emit(ToolbarEvent::Search(
                        AppViewMode::Subscription,
                        input_state.read(cx).text().to_string(),
                    ));
                }
            },
        )
        .detach();

        Self {
            app,
            data_store,
            search_input,
            subscription_search_input,
        }
    }

    /// 工具栏横条
    pub fn render_bar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (
            view_mode,
            has_selected_id,
            current_field,
            current_order,
            current_feed_field,
            current_feed_order,
        ) = {
            let ui = cx.global::<crate::app_state::ui::UiState>();
            let has_selected_id = if ui.view_mode == AppViewMode::Library {
                !ui.selected_literature_ids.is_empty()
            } else {
                !ui.selected_feed_item_ids.is_empty()
            };
            (
                ui.view_mode,
                has_selected_id,
                ui.sort_field,
                ui.sort_order,
                ui.feed_sort_field,
                ui.feed_sort_order,
            )
        };
        let lang = self.app.current_language();
        let sort_weak = cx.entity().downgrade();
        let add_weak = cx.entity().downgrade();

        div()
            .id("toolbar")
            .w_full()
            .h(rems(2.5))
            .flex_shrink_0()
            .on_action(cx.listener(|_, _: &Cancel, _, cx| {
                cx.notify();
            }))
            .child(
                h_flex()
                    .size_full()
                    .bg(cx.theme().background)
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .px_4()
                    .items_center()
                    .child(
                        h_flex().w(rems(18.75)).child(
                            div()
                                .id("search-input-wrapper")
                                .flex_grow(1.0)
                                .h_full()
                                .bg(cx.theme().background)
                                .child(
                                    Input::new(if view_mode == AppViewMode::Library {
                                        &self.search_input
                                    } else {
                                        &self.subscription_search_input
                                    })
                                    .w_full()
                                    .cleanable(true)
                                    .bg(cx.theme().background),
                                ),
                        ),
                    )
                    .child(div().id("toolbar-spacer").flex_grow(1.0).h_full())
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new("sort-trigger")
                                    .icon(IconName::ArrowUpDown)
                                    .ghost()
                                    .h(rems(1.5))
                                    .w(rems(1.5))
                                    .dropdown_menu_with_anchor(
                                        gpui::Anchor::TopRight,
                                        move |mut menu, window, _cx| {
                                            let width: Pixels =
                                                rems(6.25).to_pixels(window.rem_size());
                                            menu = menu.min_w(width);
                                            menu = menu.label(t(I18nKey::SortBy, lang));

                                            if view_mode == AppViewMode::Subscription {
                                                for (field, label_key) in [
                                                    (
                                                        FeedSortField::DateAdded,
                                                        I18nKey::SortByDateAdded,
                                                    ),
                                                    (FeedSortField::Title, I18nKey::SortByTitle),
                                                    (
                                                        FeedSortField::Source,
                                                        I18nKey::SortBySubscriptionSource,
                                                    ),
                                                ] {
                                                    let view_weak = sort_weak.clone();
                                                    menu = menu.item(
                                                        PopupMenuItem::new(t(label_key, lang))
                                                            .checked(current_feed_field == field)
                                                            .on_click(move |_, _, cx| {
                                                                if let Some(view) =
                                                                    view_weak.upgrade()
                                                                {
                                                                    view.update(cx, |_, cx| {
                                                                        cx.emit(
                                                                            ToolbarEvent::FeedSortChanged(
                                                                                field,
                                                                                current_feed_order,
                                                                            ),
                                                                        );
                                                                    });
                                                                }
                                                            }),
                                                    );
                                                }
                                                menu = menu.separator();
                                                for (order, label_key) in [
                                                    (SortOrder::Ascending, I18nKey::SortAscending),
                                                    (SortOrder::Descending, I18nKey::SortDescending),
                                                ] {
                                                    let view_weak = sort_weak.clone();
                                                    menu = menu.item(
                                                        PopupMenuItem::new(t(label_key, lang))
                                                            .checked(current_feed_order == order)
                                                            .on_click(move |_, _, cx| {
                                                                if let Some(view) =
                                                                    view_weak.upgrade()
                                                                {
                                                                    view.update(cx, |_, cx| {
                                                                        cx.emit(
                                                                            ToolbarEvent::FeedSortChanged(
                                                                                current_feed_field,
                                                                                order,
                                                                            ),
                                                                        );
                                                                    });
                                                                }
                                                            }),
                                                    );
                                                }
                                                return menu;
                                            }

                                            for (field, label_key) in [
                                                (SortField::Title, I18nKey::SortByTitle),
                                                (SortField::Author, I18nKey::SortByAuthor),
                                                (SortField::Year, I18nKey::SortByYear),
                                                (SortField::Journal, I18nKey::Publication),
                                            ] {
                                                let view_weak = sort_weak.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new(t(label_key, lang))
                                                        .checked(current_field == field)
                                                        .on_click(move |_, _, cx| {
                                                            if let Some(view) = view_weak.upgrade() {
                                                                view.update(cx, |_, cx| {
                                                                    cx.emit(ToolbarEvent::SortChanged(
                                                                        field,
                                                                        current_order,
                                                                    ));
                                                                });
                                                            }
                                                        }),
                                                );
                                            }
                                            menu = menu.separator();
                                            for (order, label_key) in [
                                                (SortOrder::Ascending, I18nKey::SortAscending),
                                                (SortOrder::Descending, I18nKey::SortDescending),
                                            ] {
                                                let view_weak = sort_weak.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new(t(label_key, lang))
                                                        .checked(current_order == order)
                                                        .on_click(move |_, _, cx| {
                                                            if let Some(view) = view_weak.upgrade() {
                                                                view.update(cx, |_, cx| {
                                                                    cx.emit(ToolbarEvent::SortChanged(
                                                                        current_field,
                                                                        order,
                                                                    ));
                                                                });
                                                            }
                                                        }),
                                                );
                                            }
                                            menu
                                        },
                                    ),
                            )
                            .when(view_mode == AppViewMode::Library, |this| {
                                this.child(
                                    Button::new("find-duplicates-trigger")
                                        .icon(IconName::DuplicateSearch)
                                        .accessibility_label(t(
                                            I18nKey::DuplicateSearch,
                                            self.app.current_language(),
                                        ))
                                        .ghost()
                                        .h(rems(1.75))
                                        .w(rems(1.75))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(|_this, _, _, cx| {
                                            cx.emit(ToolbarEvent::RunDuplicateDetection);
                                        })),
                                )
                            })
                            .child({
                                let add_button = Button::new("add-literature")
                                    .icon(IconName::Add)
                                    .ghost()
                                    .h(rems(1.5))
                                    .w(rems(1.5));
                                if view_mode == AppViewMode::Subscription {
                                    add_button
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(ToolbarEvent::AddSubscription);
                                        }))
                                        .into_any_element()
                                } else {
                                    add_button
                                        .dropdown_menu_with_anchor(
                                            gpui::Anchor::TopRight,
                                            move |mut menu, window, _cx| {
                                                let width: Pixels =
                                                    rems(7.5).to_pixels(window.rem_size());
                                                menu = menu.min_w(width);
                                                for (label, event) in [
                                                    (
                                                        t(I18nKey::ManualAdd, lang),
                                                        ToolbarEvent::OpenManualAdd,
                                                    ),
                                                    ("BibTeX", ToolbarEvent::OpenFetch(FetchMode::BibTeX)),
                                                    ("DOI", ToolbarEvent::OpenFetch(FetchMode::Doi)),
                                                    ("arXiv", ToolbarEvent::OpenFetch(FetchMode::ArXiv)),
                                                    ("DBLP", ToolbarEvent::OpenFetch(FetchMode::Dblp)),
                                                    ("OpenAlex", ToolbarEvent::OpenFetch(FetchMode::OpenAlex)),
                                                ] {
                                                    let view_weak = add_weak.clone();
                                                    let event = event.clone();
                                                    let is_manual =
                                                        matches!(event, ToolbarEvent::OpenManualAdd);
                                                    menu = menu.item(
                                                        PopupMenuItem::new(label).on_click(
                                                            move |_, _, cx| {
                                                                if let Some(view) =
                                                                    view_weak.upgrade()
                                                                {
                                                                    let event = event.clone();
                                                                    view.update(cx, |_, cx| {
                                                                        cx.emit(event);
                                                                    });
                                                                }
                                                            },
                                                        ),
                                                    );
                                                    if is_manual {
                                                        menu = menu.separator();
                                                    }
                                                }
                                                menu
                                            },
                                        )
                                        .into_any_element()
                                }
                            })
                            .when(has_selected_id, |this| {
                                this.child(
                                    Button::new("close-details-panel")
                                        .icon(IconName::PanelRight)
                                        .ghost()
                                        .h(rems(1.5))
                                        .w(rems(1.5))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            crate::app_state::ui::UiState::update(cx, |state| {
                                                state.selected_literature_ids.clear();
                                                state.selected_feed_item_ids.clear();
                                            });
                                        })),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ToolbarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_bar(window, cx)
    }
}
