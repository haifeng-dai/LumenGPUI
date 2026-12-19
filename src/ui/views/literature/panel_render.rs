use crate::app_state::theme::surface;
use crate::ui::views::literature::{FolderDragInfo, LiteratureDragInfo};
use crate::ui::{
    components::muted_input,
    views::main_window::{Cancel, ContextMenuType},
};
use components::IconName;
use gpui::prelude::*;
use services::sync::{DatabaseSyncStatus, FileSyncStatus};
use std::ops::Range;

use gpui::{
    AnyElement, AppContext, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, Point, SharedString,
    Window, div, px, rems, uniform_list,
};
use gpui_component::{
    ActiveTheme, Icon, Sizable, Theme,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
};
use i18n::{I18nKey, t};
use log::{debug, error, info, warn};
use models::Folder;
use std::rc::Rc;
use std::sync::Arc;

use super::panel::LiteraturePanel;

impl Render for LiteraturePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let surface = surface(cx);
        let ui = cx.global::<crate::app_state::ui::UiState>();
        let (sync_status, file_status) = if let Ok(state) = self.app.sync_state.lock() {
            (
                state.database_sync_status.clone(),
                state.file_sync_status.clone(),
            )
        } else {
            (DatabaseSyncStatus::Idle, FileSyncStatus::Idle)
        };
        let (folders, mut tags) = {
            let ds = self.data_store.read(cx);
            let mut tag_counts = std::collections::HashMap::<&str, usize>::new();
            let folder_literatures = services::query::data::get_folder_literatures(
                &ds.literatures,
                &ds.tags,
                &ui.selected_folder_id,
                &None,
                ui.sort_field,
                ui.sort_order,
            );
            for literature in folder_literatures {
                for name in &literature.tags {
                    *tag_counts.entry(name.as_str()).or_default() += 1;
                }
            }
            let tags: Vec<(Arc<models::Tag>, usize)> = ds
                .tags
                .iter()
                .filter_map(|(tag, _)| {
                    tag_counts
                        .get(tag.name.as_str())
                        .map(|count| (tag.clone(), *count))
                })
                .collect();
            (ds.folders.clone(), tags)
        };
        debug!(
            "[LiteraturePanel::render] 从 DataStore 读取的计数: all={}, uncategorized={}, trash={}",
            folders
                .iter()
                .find(|f| f.id == models::ids::FOLDER_ALL)
                .map_or(0, |f| f.literature_count),
            folders
                .iter()
                .find(|f| f.id == models::ids::FOLDER_UNCATEGORIZED)
                .map_or(0, |f| f.literature_count),
            folders
                .iter()
                .find(|f| f.id == models::ids::FOLDER_TRASH)
                .map_or(0, |f| f.literature_count)
        );
        let (selected_folder_id, selected_tag_id) =
            (ui.selected_folder_id.clone(), ui.selected_tag_id.clone());
        let lang = self.app.current_language();
        let config = &cx.global::<crate::app_state::config::ConfigStore>().inner;
        let db_enabled = config.database.use_remote;
        let enabled = db_enabled || config.webdav.enabled || config.google_drive.enabled;
        let flags = self.app.sync_composite_flags();
        let running = matches!(sync_status, DatabaseSyncStatus::Syncing)
            || matches!(file_status, FileSyncStatus::Syncing);
        let warning = flags.setup_blocked
            || flags.partial_failure_count > 0
            || flags.database_conflict_count > 0
            || flags.file_conflict_count > 0
            || flags.unrecoverable_count > 0
            || flags.last_error_category.is_some()
            || matches!(
                sync_status,
                DatabaseSyncStatus::Conflict
                    | DatabaseSyncStatus::PartialFailure
                    | DatabaseSyncStatus::RemoteVersionRegression
            )
            || matches!(
                file_status,
                FileSyncStatus::NeedsAttention | FileSyncStatus::PartialFailure
            );
        let queued = self
            .app
            .sync_state
            .lock()
            .map(|state| state.database_queued || state.file_queued)
            .unwrap_or(false)
            || self.app.sync_service.configuration_pending();
        let waiting = queued
            || matches!(sync_status, DatabaseSyncStatus::PendingLocalChanges)
            || matches!(file_status, FileSyncStatus::Waiting);
        // 按名称排序标签
        tags.sort_by_key(|a| a.0.name.to_lowercase());

        let parent_view = self.parent_view.clone();
        let theme = cx.theme().clone();

        div()
            .flex()
            .flex_col()
            .w_full()
            .flex_grow(1.0)
            .overflow_hidden()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .relative()
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                if let Some((rid, _)) = this.renaming.take() {
                    let is_new = {
                        let data = this.data_store.read(cx);
                        data.folders
                            .iter()
                            .find(|f| f.id == rid)
                            .is_some_and(|f| f.name.is_empty())
                    };
                    if is_new {
                        let _ = this.app.delete_folder(&rid);
                    }
                    cx.notify();
                }
                this.tag_renaming = None;
            }))
            .child({
                let all_count = folders
                    .iter()
                    .find(|f| f.id == models::ids::FOLDER_ALL)
                    .map_or(0, |f| f.literature_count);
                let uncategorized_count = folders
                    .iter()
                    .find(|f| f.id == models::ids::FOLDER_UNCATEGORIZED)
                    .map_or(0, |f| f.literature_count);
                let trash_count = folders
                    .iter()
                    .find(|f| f.id == models::ids::FOLDER_TRASH)
                    .map_or(0, |f| f.literature_count);

                div()
                    .flex()
                    .flex_col()
                    .flex_grow(1.0)
                    .min_h_0()
                    .child(self.render_static_item(
                        StaticItemProps {
                            icon_builder: Box::new(|color| {
                                Icon::new(IconName::BookOpen)
                                    .small()
                                    .text_color(color)
                                    .into_any_element()
                            }),
                            text: t(I18nKey::AllLiterature, lang).to_string(),
                            count: all_count.to_string(),
                            is_selected: selected_folder_id.as_deref() == Some(models::ids::FOLDER_ALL),
                            id: models::ids::FOLDER_ALL.to_string(),
                            theme: theme.clone(),
                        },
                        cx,
                    ))
                    .child(self.render_static_item(
                        StaticItemProps {
                            icon_builder: Box::new(|color| {
                                Icon::new(IconName::File)
                                    .size(rems(1.0))
                                    .text_color(color)
                                    .into_any_element()
                            }),
                            text: t(I18nKey::Uncategorized, lang).to_string(),
                            count: uncategorized_count.to_string(),
                            is_selected: selected_folder_id.as_deref() == Some(models::ids::FOLDER_UNCATEGORIZED),
                            id: models::ids::FOLDER_UNCATEGORIZED.to_string(),
                            theme: theme.clone(),
                        },
                        cx,
                    ))
                    .child(self.render_static_item(
                        StaticItemProps {
                            icon_builder: Box::new(|color| {
                                Icon::new(IconName::Trash)
                                    .size(rems(1.0))
                                    .text_color(color)
                                    .into_any_element()
                            }),
                            text: t(I18nKey::Trash, lang).to_string(),
                            count: trash_count.to_string(),
                            is_selected: selected_folder_id.as_deref() == Some(models::ids::FOLDER_TRASH),
                            id: models::ids::FOLDER_TRASH.to_string(),
                            theme: theme.clone(),
                        },
                        cx,
                    ))
                    .child(div().h(rems(0.0625)).bg(theme.border).my_2().mx_4())
                    // 1. 文件夹列表 (flex_1, 占用上方剩余空间)
                    .child({
                        let parent = parent_view.clone();
                        div()
                            .id("folder-list")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            // 拖放支持：移动到根目录
                            .on_drop(cx.listener(|this, drag_info: &FolderDragInfo, _, cx| {
                                let source_folder_id = &drag_info.folder_id;

                                // 检查是否已经在根目录
                                let is_already_root = {
                                     let data = this.data_store.read(cx);
                                     data.folders.iter()
                                         .find(|f| f.id == *source_folder_id)
                                         .is_some_and(|f| f.parent_id.is_none())
                                };

                                if is_already_root {
                                    return;
                                }

                                info!("移动文件夹 {source_folder_id} -> Root");
                                 let _ = this.app.move_folder(
                                     source_folder_id,
                                     None
                                 );
                                 cx.notify();
                            }))
                            // 拖拽悬停样式 (全局区域)
                            .drag_over::<FolderDragInfo>({
                                move |style, _, _, _| {
                                    style
                                        .bg(surface.selected_faint)
                                }
                            })
                            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, window, cx| {
                                // 空白区域触发“新建文件夹”菜单
                                if let Some(mw) = parent.upgrade() {
                                    mw.update(cx, |mw, cx| {
                                        mw.show_context_menu(
                                            event.position,
                                            ContextMenuType::Folder(None),
                                            window,
                                            cx,
                                        );
                                    });
                                }
                            })
                            .child({
                                // 获取展开状态
                                let expanded_ids = self
                                    .app
                                    .local_state
                                    .read()
                                    .map(|s| s.expanded_folder_ids.clone())
                                    .unwrap_or_default();
                                // 拍平成平面列表
                                let entries = Rc::new(self.flatten_folders(
                                    &folders,
                                    None,
                                    0,
                                    &expanded_ids,
                                ));
                                let entry_count = entries.len();
                                let entries_clone = entries.clone();
                                let selected_id = selected_folder_id.clone();

                                uniform_list("folder-tree", entry_count, {
                                    cx.processor(move |this, visible_range: Range<usize>, _window, cx| {
                                        let mut items = Vec::with_capacity(
                                            visible_range.len(),
                                        );
                                        let theme = cx.theme().clone();
                                        for ix in visible_range {
                                            let entry = &entries_clone[ix];
                                            let is_selected =
                                                selected_id.as_deref() == Some(entry.folder.id.as_str());
                                            let is_renaming = this
                                                .renaming
                                                .as_ref()
                                                .is_some_and(|(rid, _)| {
                                                    rid == &entry.folder.id
                                                });

                                            let item: AnyElement = if is_renaming {
                                                let (rid, input_state) = this
                                                    .renaming
                                                    .as_ref()
                                                    .unwrap();
                                                let rid = rid.clone();
                                                let input_state = input_state.clone();
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .px_3()
                                                    .pl(rems(
                                                        1.0 * entry.depth as f32 + 0.25,
                                                    ))
                                                    .py_0p5()
                                                    .mx_2()
                                                    .on_key_down(cx.listener(
                                                        move |this,
                                                              event: &KeyDownEvent,
                                                              _,
                                                              cx| {
                                                            if event.keystroke.key
                                                                == "escape"
                                                            {
                                                                let is_new = {
                                                                    let data = this
                                                                        .data_store
                                                                        .read(cx);
                                                                    data.folders
                                                                        .iter()
                                                                        .find(|f| {
                                                                            f.id == rid
                                                                        })
                                                                        .is_some_and(
                                                                            |f| {
                                                                                f.name
                                                                                    .is_empty()
                                                                            },
                                                                        )
                                                                };
                                                                if is_new {
                                                                    let _ = this
                                                                        .app
                                                                        .delete_folder(
                                                                            &rid,
                                                                        );
                                                                }
                                                                this.renaming = None;
                                                                cx.notify();
                                                            }
                                                        },
                                                    ))
                                                    .child(
                                                        h_flex()
                                                            .gap_1()
                                                            .items_center()
                                                            .w_full()
                                                            .child(
                                                                div()
                                                                    .w(rems(0.75))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .children(entry.has_children.then(|| {
                                                                        Icon::new(if entry.is_expanded {
                                                                            IconName::ChevronDown
                                                                        } else {
                                                                            IconName::ChevronRight
                                                                        })
                                                                        .small()
                                                                    })),
                                                            )
                                                            .child(
                                                                Icon::new(if entry.is_expanded {
                                                                    IconName::FolderOpen
                                                                } else {
                                                                    IconName::Folder
                                                                })
                                                                .small(),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .rounded_sm()
                                                                    .bg(theme.muted)
                                                                    .child(
                                                                        Input::new(&input_state)
                                                                            .small()
                                                                            .h(rems(1.25))
                                                                            .appearance(false),
                                                                    ),
                                                            ),
                                                    )
                                                    .into_any_element()
                                            } else {
                                                let folder_id = entry.folder.id.clone();
                                                let folder_id_right = folder_id.clone();
                                                let folder_id_drop = folder_id.clone();
                                                let folder_id_folder_drop =
                                                    folder_id.clone();
                                                let folder_id_drag = folder_id.clone();
                                                let folder_name_drag =
                                                    entry.folder.name.clone();

                                                let icon = if entry.is_expanded {
                                                    IconName::FolderOpen
                                                } else {
                                                    IconName::Folder
                                                };
                                                let chevron = if entry.has_children {
                                                    if entry.is_expanded {
                                                        Some(IconName::ChevronDown)
                                                    } else {
                                                        Some(IconName::ChevronRight)
                                                    }
                                                } else {
                                                    None
                                                };
                                                let parent_mw = this.parent_view.clone();

                                                div()
                                                    .id(SharedString::from(format!(
                                                        "folder-item-wrapper-{}",
                                                        folder_id
                                                    )))
                                                    .on_drop(cx.listener({
                                                        let folder_id =
                                                            folder_id_drop.clone();
                                                        move |this,
                                                              drag_info:
                                                              &LiteratureDragInfo,
                                                              _,
                                                              cx| {
                                                            info!(
                                                                "拖放文献到文件夹: {} 篇文献 -> {}",
                                                                drag_info.count(),
                                                                folder_id
                                                            );
                                                            for lit_id in
                                                                &drag_info
                                                                    .literature_ids
                                                            {
                                                                if let Err(e) = this
                                                                    .app
                                                                    .add_literature_to_folder(
                                                                        lit_id,
                                                                        &folder_id,
                                                                    )
                                                                {
                                                                    error!(
                                                                        "添加文献到文件夹失败: {e}"
                                                                    );
                                                                }
                                                            }
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .on_drop(cx.listener({
                                                        let target_folder_id =
                                                            folder_id_folder_drop;
                                                        move |this,
                                                              drag_info:
                                                              &FolderDragInfo,
                                                              _,
                                                              cx| {
                                                            let source_folder_id =
                                                                &drag_info.folder_id;
                                                            if source_folder_id
                                                                == &target_folder_id
                                                            {
                                                                return;
                                                            }
                                                            let data = this
                                                                .data_store
                                                                .read(cx);
                                                            let is_descendant = {
                                                                let mut current_id =
                                                                    Some(
                                                                        target_folder_id
                                                                            .clone(),
                                                                    );
                                                                let mut found = false;
                                                                while let Some(
                                                                    cid,
                                                                ) = current_id
                                                                {
                                                                    if cid
                                                                        == *source_folder_id
                                                                    {
                                                                        found = true;
                                                                        break;
                                                                    }
                                                                    if let Some(
                                                                        folder,
                                                                    ) = data
                                                                        .folders
                                                                        .iter()
                                                                        .find(|f| {
                                                                            f.id == cid
                                                                        })
                                                                    {
                                                                        current_id =
                                                                            folder
                                                                                .parent_id
                                                                                .clone();
                                                                    } else {
                                                                        break;
                                                                    }
                                                                }
                                                                found
                                                            };
                                                            if is_descendant {
                                                                warn!(
                                                                    "无法移动文件夹: 目标是源的子文件夹"
                                                                );
                                                                return;
                                                            }
                                                            let is_already_parent = data
                                                                .folders
                                                                .iter()
                                                                .find(|f| {
                                                                    f.id
                                                                        == *source_folder_id
                                                                })
                                                                .is_some_and(|f| {
                                                                    f.parent_id.as_ref()
                                                                        == Some(
                                                                            &target_folder_id,
                                                                        )
                                                                });
                                                            if is_already_parent {
                                                                return;
                                                            }
                                                            info!(
                                                                "移动文件夹 {source_folder_id} -> {target_folder_id}"
                                                            );
                                                            let _ = this
                                                                .app
                                                                .move_folder(
                                                                    source_folder_id,
                                                                    Some(
                                                                        target_folder_id
                                                                            .clone(),
                                                                    ),
                                                                );
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .drag_over::<LiteratureDragInfo>({
                                                        let theme = theme.clone();
                                                        move |style, _, _, _| {
                                                            style
                                                                .bg(surface.selected_hover)
                                                                .border_1()
                                                                .border_color(
                                                                    theme.primary,
                                                                )
                                                                .rounded_md()
                                                        }
                                                    })
                                                    .drag_over::<FolderDragInfo>({
                                                        let theme = theme.clone();
                                                        move |style, _, _, _| {
                                                            style
                                                                .bg(surface.selected_hover)
                                                                .border_1()
                                                                .border_color(
                                                                    theme.primary,
                                                                )
                                                                .rounded_md()
                                                        }
                                                    })
                                                    .on_mouse_down(
                                                        MouseButton::Right,
                                                        cx.listener({
                                                            let folder_id =
                                                                folder_id_right.clone();
                                                            let parent_mw =
                                                                parent_mw.clone();
                                                            move |this,
                                                                  event:
                                                                  &MouseDownEvent,
                                                                  window,
                                                                  cx| {
                                                                cx.stop_propagation();
                                                                this.select_folder(
                                                                    folder_id.clone(),
                                                                    cx,
                                                                );
                                                                if let Some(mw) =
                                                                    parent_mw.upgrade()
                                                                {
                                                                    mw.update(
                                                                        cx,
                                                                        |mw, cx| {
                                                                            mw
                                                                                .show_context_menu(
                                                                                    event
                                                                                        .position,
                                                                                    ContextMenuType::Folder(
                                                                                        Some(
                                                                                            folder_id.clone(),
                                                                                        ),
                                                                                    ),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                        }),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(
                                                                format!(
                                                                    "folder-item-inner-{}",
                                                                    folder_id
                                                                ),
                                                            ))
                                                            .on_drag(
                                                                FolderDragInfo::new(
                                                                    folder_id_drag,
                                                                    folder_name_drag,
                                                                ),
                                                                |drag_info,
                                                                 _point,
                                                                 _window,
                                                                 cx| {
                                                                    cx.new(|_| {
                                                                        drag_info
                                                                            .clone()
                                                                            .with_position(
                                                                                Point::new(
                                                                                    px(
                                                                                        0.0,
                                                                                    ),
                                                                                    px(
                                                                                        0.0,
                                                                                    ),
                                                                                ),
                                                                            )
                                                                    })
                                                                },
                                                            )
                                                            .flex()
                                                            .items_center()
                                                            .px_3()
                                                            .py_0p5()
                                                            .pl(rems(
                                                                1.0 * entry.depth as f32
                                                                    + 0.25,
                                                            ))
                                                            .mx_2()
                                                            .rounded_md()
                                                            .when(
                                                                is_selected,
                                                                |s| {
                                                                     s.bg(
                                                                         theme.primary,
                                                                     )
                                                                    .text_color(
                                                                        theme.primary_foreground,
                                                                    )
                                                                },
                                                            )
                                                            .when(
                                                                !is_selected,
                                                                |s| {
                                                                    s.hover(|s| {
                                                                        s.bg(theme.primary.opacity(0.15))
                                                                    })
                                                                },
                                                            )
                                                            .on_click(cx.listener({
                                                                let folder_id =
                                                                    folder_id.clone();
                                                                let has_children = entry.has_children;
                                                                move |this: &mut Self,
                                                                      event:
                                                                      &gpui::ClickEvent,
                                                                      _,
                                                                      cx| {
                                                                    if event
                                                                        .click_count()
                                                                        == 2
                                                                    {
                                                                        if has_children {
                                                                            this
                                                                                .toggle_folder_expansion(
                                                                                    folder_id
                                                                                        .clone(),
                                                                                );
                                                                        }
                                                                    } else {
                                                                        this
                                                                            .select_folder(
                                                                                folder_id
                                                                                    .clone(),
                                                                                cx,
                                                                            );
                                                                    }
                                                                    cx.notify();
                                                                }
                                                            }))
                                                            .child(
                                                                h_flex()
                                                                    .w_full()
                                                                    .justify_between()
                                                                    .child(
                                                                        h_flex()
                                                                            .gap_1()
                                                                            .child(
                                                                                div()
                                                                                    .id(SharedString::from(
                                                                                        format!(
                                                                                            "folder-item-chevron-{}",
                                                                                            folder_id
                                                                                        ),
                                                                                    ))
                                                                                    .w(rems(0.75))
                                                                                    .flex()
                                                                                    .items_center()
                                                                                    .justify_center()
                                                                                    .cursor_pointer()
                                                                                    .on_click(
                                                                                        cx.listener({
                                                                                            let folder_id = folder_id.clone();
                                                                                            let has_children = entry.has_children;
                                                                                            move |this: &mut Self, _, _, cx| {
                                                                                                if has_children {
                                                                                                    cx.stop_propagation();
                                                                                                    this.toggle_folder_expansion(folder_id.clone());
                                                                                                    cx.notify();
                                                                                                }
                                                                                            }
                                                                                        }),
                                                                                    )
                                                                                    .children(chevron.map(|c| {
                                                                                        Icon::new(c)
                                                                                            .xsmall()
                                                                                            .text_color(
                                                                                                if is_selected { theme.primary_foreground } else { theme.muted_foreground },
                                                                                            )
                                                                                    }))
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .id(SharedString::from(
                                                                                        format!(
                                                                                            "folder-item-icon-{}",
                                                                                            folder_id
                                                                                        ),
                                                                                    ))
                                                                                    .flex()
                                                                                    .items_center()
                                                                                    .justify_center()
                                                                                    .when(entry.has_children, |s| {
                                                                                        s.cursor_pointer()
                                                                                    })
                                                                                    .on_click(
                                                                                        cx.listener({
                                                                                            let folder_id = folder_id.clone();
                                                                                            let has_children = entry.has_children;
                                                                                            move |this: &mut Self, _, _, cx| {
                                                                                                if has_children {
                                                                                                    cx.stop_propagation();
                                                                                                    this.toggle_folder_expansion(folder_id.clone());
                                                                                                    cx.notify();
                                                                                                }
                                                                                            }
                                                                                        }),
                                                                                    )
                                                                                    .child(
                                                                                        Icon::new(icon)
                                                                                            .small()
                                                                                            .text_color(
                                                                                                if is_selected { theme.primary_foreground } else { theme.foreground },
                                                                                            ),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_sm()
                                                                                    .text_color(
                                                                                        if is_selected { theme.primary_foreground } else { theme.foreground },
                                                                                    )
                                                                                    .child(
                                                                                        entry
                                                                                            .folder
                                                                                            .name
                                                                                            .clone(),
                                                                                    ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_xs()
                                                                            .text_color(
                                                                                if is_selected { theme.primary_foreground } else { theme.muted_foreground },
                                                                            )
                                                                            .child(
                                                                                entry
                                                                                    .folder
                                                                                    .literature_count
                                                                                    .to_string(),
                                                                            ),
                                                                    ),
                                                            ),
                                                    )
                                                    .into_any_element()
                                            };
                                            items.push(item);
                                        }
                                        items
                                    })
                                })
                                .flex_grow_1()
                                .size_full()
                                .track_scroll(&self.folder_list_scroll_handle)
                            })
                    })
                    // 2. 标签容器
                    .child(
                        div()
                            .id("tag-container")
                            .flex()
                            .flex_col()
                            .flex_shrink_0()
                            .max_h(rems(8.0))
                            .overflow_y_scroll()
                            .border_t_1()
                            .border_color(surface.border_faint)
                            .bg(theme.sidebar)
                            .child(
                                div()
                                    .id("tag-scroll-list")
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_x_2()
                                    .gap_y_1()
                                    .p_3()
                                    .children(tags.iter().map(|(tag, _count)| {
                                            if let Some((rid, input_state)) = &self.tag_renaming
                                                && rid == &tag.id
                                            {
                                                let rid = rid.clone();
                                                return div()
                                                        .w_full()
                                                        .mb_1()
                                                        .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                                                             if event.keystroke.key == "escape" {
                                                                 let is_new = {
                                                                     let data = this.data_store.read(cx);
                                                                     data.tags
                                                                         .iter()
                                                                         .find(|(t, _)| t.id == rid)
                                                                         .is_some_and(|(t, _)| t.name.is_empty())
                                                                 };

                                                                if is_new {
                                                                    let _ = this.app.tag_service.delete_tag(&this.app.db, || this.app.notify_data_changed(), &rid);
                                                                }
                                                                this.tag_renaming = None;
                                                                cx.notify();
                                                            }
                                                        }))
                                                        .child(muted_input(input_state, &theme))
                                                        .into_any_element();
                                            }
                                            self.render_tag_item(tag, selected_tag_id.as_deref(), &theme, cx).into_any_element()
                                        }))
                                )
                    )
            })
            .child(
                h_flex()
                    .flex_shrink_0()
                    .flex_wrap()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(surface.border_faint)
                    .child({
                        let icon = if running {
                            Icon::new(IconName::LoaderCircle).small().text_color(theme.primary)
                        } else if enabled && warning {
                            Icon::new(IconName::TriangleAlert).small().text_color(theme.warning)
                        } else if enabled && waiting {
                            Icon::new(IconName::TriangleAlert).small().text_color(theme.muted_foreground)
                        } else {
                            Icon::new(IconName::Cloud).small().text_color(theme.muted_foreground)
                        };
                        let count = flags.database_conflict_count + flags.file_conflict_count + flags.unrecoverable_count;
                        Button::new("btn-sync")
                            .child(icon)
                            .when(count > 0, |button| button.child(div().text_xs().child(count.to_string())))
                            .ghost().xsmall()
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(parent) = this.parent_view.upgrade() {
                                    parent.update(cx, |main, cx| main.open_sync_action(window, cx));
                                }
                            }))
                    }),
            )
    }
}

pub(crate) struct FolderTreeEntry {
    pub(crate) folder: Arc<Folder>,
    pub(crate) depth: usize,
    pub(crate) is_expanded: bool,
    pub(crate) has_children: bool,
}
pub(crate) struct StaticItemProps {
    pub(crate) icon_builder: Box<dyn Fn(Hsla) -> AnyElement>,
    pub(crate) text: String,
    pub(crate) count: String,
    pub(crate) is_selected: bool,
    pub(crate) id: String,
    pub(crate) theme: Theme,
}
