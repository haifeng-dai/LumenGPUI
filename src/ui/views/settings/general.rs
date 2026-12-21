use crate::app_state::config::ConfigStore;
use crate::ui::notification::{NotificationType, show_notification};
use components::IconName;
use components::muted_input;
use gpui::prelude::*;
use gpui::{AppContext, AsyncApp, Entity, div, rems};
use gpui_component::{
    ActiveTheme, Icon,
    button::Button,
    h_flex,
    input::{InputEvent, InputState},
    select::Select,
    setting::{SettingGroup, SettingItem, SettingPage},
    tab::{Tab, TabBar},
    v_flex,
};
use i18n::{I18nKey, t, tf};
use services::{
    app::{BatchRenameFailureKind, BatchRenameSaveError, MainApp},
    utils::filename,
};
use std::sync::Arc;

use super::{
    SettingsWindow, config_bool, config_str, lang, path_picker_element, set_config_bool,
    set_config_str, switch_setting_item,
};

impl SettingsWindow {
    pub(super) fn general_page(&self, app: Arc<MainApp>, cx: &mut Context<Self>) -> SettingPage {
        let l = lang(cx);

        // ── Library Settings group ─────────────────────────────────

        let app_for_lib = app.clone();
        let library_group = {
            SettingGroup::new()
                .title(t(I18nKey::LibrarySettings, l))
                .item(SettingItem::render({
                    move |_, window, cx| {
                        let l = lang(cx);
                        path_picker_element(
                            "base-dir",
                            |cx| {
                                cx.global::<ConfigStore>()
                                    .inner
                                    .base_dir
                                    .to_string_lossy()
                                    .to_string()
                                    .into()
                            },
                            |v, cx| {
                                cx.update_global::<ConfigStore, _>(|store, _| {
                                    store.inner.base_dir = v.to_string().into();
                                });
                            },
                            t(I18nKey::DatabaseDir, l).into(),
                            t(I18nKey::DatabaseDir, l),
                            t(I18nKey::DatabaseDirDesc, l),
                            window,
                            cx,
                        )
                        .into_any_element()
                    }
                }))
                .item(SettingItem::render({
                    move |_, window, cx| {
                        let l = lang(cx);
                        path_picker_element(
                            "attachment-path",
                            |cx| {
                                cx.global::<ConfigStore>()
                                    .inner
                                    .attachment_path
                                    .to_string_lossy()
                                    .to_string()
                                    .into()
                            },
                            |v, cx| {
                                cx.update_global::<ConfigStore, _>(|store, _| {
                                    store.inner.attachment_path = v.to_string().into();
                                });
                            },
                            t(I18nKey::AttachmentDir, l).into(),
                            t(I18nKey::AttachmentDir, l),
                            t(I18nKey::AttachmentDirDesc, l),
                            window,
                            cx,
                        )
                        .into_any_element()
                    }
                }))
                .item(SettingItem::render({
                    let app = app_for_lib.clone();
                    move |_, p_window, cx| {
                        let l = lang(cx);

                        // Build input state first, before borrowing theme
                        struct FnState {
                            input: Entity<InputState>,
                            _sub: gpui::Subscription,
                        }
                        let template = cx.global::<ConfigStore>().inner.filename_template.clone();
                        let state = p_window.use_keyed_state::<FnState>(
                            "filename-template-input",
                            cx,
                            |window, cx| {
                                let input = cx
                                    .new(|cx| InputState::new(window, cx).default_value(template));
                                let _sub = cx.subscribe(&input, {
                                    move |_, emitter, event: &InputEvent, cx| {
                                        if let InputEvent::Change = event {
                                            let v = emitter.read(cx).value();
                                            cx.update_global::<ConfigStore, _>(|store, _| {
                                                store.inner.filename_template = v.to_string();
                                            });
                                        }
                                    }
                                });
                                FnState { input, _sub }
                            },
                        );

                        let theme = cx.theme();
                        let preview_options = filename::FilenameOptions::new(
                            "He",
                            "Kaiming",
                            "2022",
                            "Masked Autoencoders Are Scalable Vision Learners",
                            "CVPR",
                            "pdf",
                            true,
                        );
                        let active_template =
                            cx.global::<ConfigStore>().inner.filename_template.clone();
                        let preview_name = filename::generate_filename_from_template(
                            &active_template,
                            &preview_options,
                        );

                        v_flex()
                            .gap_2()
                            .w_full()
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(t(I18nKey::FilenameTemplate, l)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .whitespace_normal()
                                            .child(t(I18nKey::FilenameTemplateDesc, l)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(muted_input(&state.read(cx).input, theme).flex_grow(1.0))
                                    .child(
                                        Button::new("batch-rename")
                                            .child(t(I18nKey::BatchRename, l))
                                            .w(rems(4.5))
                                            .on_click({
                                                let app = app.clone();
                                                let language = l;
                                                move |_, _, cx| {
                                                    let template = cx
                                                        .global::<ConfigStore>()
                                                        .inner
                                                        .filename_template
                                                        .clone();
                                                    let app = app.clone();
                                                    cx.spawn(move |async_cx: &mut AsyncApp| {
                                                        let app = app.clone();
                                                        let async_cx = async_cx.clone();
                                                        async move {
                                                            let result =
                                                                app.batch_rename_files(&template);
                                                            async_cx.update(|cx| match result {
                                                                Ok(summary) if summary.failures.is_empty() => {
                                                                    show_notification(
                                                                        NotificationType::Success,
                                                                        tf(
                                                                            I18nKey::BatchRenameCompleted,
                                                                            language,
                                                                            &[&summary.success.to_string(), &summary.skipped.to_string()],
                                                                        ),
                                                                        cx,
                                                                    );
                                                                }
                                                                Ok(summary) => {
                                                                    let details = summary
                                                                        .failures
                                                                        .iter()
                                                                        .take(3)
                                                                        .map(|failure| {
                                                                            let reason = match &failure.kind {
                                                                                BatchRenameFailureKind::SourceNotRegularFile { path } => tf(
                                                                                    I18nKey::BatchRenameSourceNotRegularFile,
                                                                                    language,
                                                                                    &[path],
                                                                                ),
                                                                                BatchRenameFailureKind::SourceNameUnreadable => t(
                                                                                    I18nKey::BatchRenameSourceNameUnreadable,
                                                                                    language,
                                                                                ).to_string(),
                                                                                BatchRenameFailureKind::TargetExists { path } => tf(
                                                                                    I18nKey::BatchRenameTargetExists,
                                                                                    language,
                                                                                    &[path],
                                                                                ),
                                                                                BatchRenameFailureKind::RenameFailed { error } => tf(
                                                                                    I18nKey::BatchRenameRenameFailed,
                                                                                    language,
                                                                                    &[error],
                                                                                ),
                                                                            };
                                                                            format!("{}: {}", failure.attachment_id, reason)
                                                                        })
                                                                        .collect::<Vec<_>>()
                                                                        .join("; ");
                                                                    show_notification(
                                                                        NotificationType::Error,
                                                                        tf(
                                                                            I18nKey::BatchRenameCompletedWithFailures,
                                                                            language,
                                                                            &[
                                                                                &summary.success.to_string(),
                                                                                &summary.skipped.to_string(),
                                                                                &summary.failures.len().to_string(),
                                                                                &details,
                                                                            ],
                                                                        ),
                                                                        cx,
                                                                    );
                                                                }
                                                                Err(error) => {
                                                                    let message = if let Some(save_error) =
                                                                        error.downcast_ref::<BatchRenameSaveError>()
                                                                    {
                                                                        tf(
                                                                            I18nKey::BatchRenameSaveFailed,
                                                                            language,
                                                                            &[&save_error.detail],
                                                                        )
                                                                    } else {
                                                                        let detail = error.to_string();
                                                                        tf(I18nKey::BatchRenameFailed, language, &[&detail])
                                                                    };
                                                                    show_notification(
                                                                        NotificationType::Error,
                                                                        message,
                                                                        cx,
                                                                    );
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                }
                                            }),
                                    )
                                    .child(
                                        Button::new("cleanup-orphaned")
                                            .child(t(I18nKey::CleanupOrphanedFiles, l))
                                            .w(rems(4.5))
                                            .on_click({
                                                let app = app.clone();
                                                move |_, _, cx| {
                                                    let app = app.clone();
                                                    cx.spawn(move |_: &mut AsyncApp| {
                                                        let app = app.clone();
                                                        async move {
                                                            if let Err(e) =
                                                                app.cleanup_orphaned_files()
                                                            {
                                                                log::error!(
                                                                    "清理孤立文件失败: {e}"
                                                                );
                                                            }
                                                        }
                                                    })
                                                    .detach();
                                                }
                                            }),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(format!("{}: ", t(I18nKey::Preview, l))),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.primary)
                                            .child(preview_name),
                                    ),
                            )
                            .into_any_element()
                    }
                }))
        };

        // ── PDF Viewer Settings group ──────────────────────────────

        let pdf_group = {
            SettingGroup::new()
                .title(t(I18nKey::PdfViewerSettings, l))
                .item(switch_setting_item(
                    "pdf-use-custom-switch",
                    |l| t(I18nKey::UseCustomPdfViewer, l).into(),
                    config_bool(|c| c.pdf_viewer.use_custom),
                    set_config_bool(|c| &mut c.pdf_viewer.use_custom),
                ))
                .item(SettingItem::render(move |_, window, cx| {
                    let enabled = cx.global::<ConfigStore>().pdf_viewer.use_custom;
                    if !enabled {
                        return div().into_any_element();
                    }

                    let cfg_get = config_str(|c| &c.pdf_viewer.macos_app);
                    let cfg_set = set_config_str(|c| &mut c.pdf_viewer.macos_app);

                    v_flex()
                        .gap_4()
                        .when(cfg!(target_os = "macos"), |this| {
                            this.child(path_picker_element(
                                "pdf-macos",
                                move |cx| cfg_get(cx),
                                move |v, cx| cfg_set(v, cx),
                                t(I18nKey::SelectMacosPdfReader, lang(cx)).into(),
                                t(I18nKey::PdfViewerPathMacos, lang(cx)),
                                "",
                                window,
                                cx,
                            ))
                        })
                        .when(cfg!(target_os = "windows"), |this| {
                            this.child(path_picker_element(
                                "pdf-windows",
                                config_str(|c| &c.pdf_viewer.windows_app),
                                set_config_str(|c| &mut c.pdf_viewer.windows_app),
                                t(I18nKey::SelectWindowsPdfReader, lang(cx)).into(),
                                t(I18nKey::PdfViewerPathWindows, lang(cx)),
                                "",
                                window,
                                cx,
                            ))
                        })
                        .into_any_element()
                }))
        };

        // ── Citation group ─────────────────────────────────────────

        let citation_group = {
            SettingGroup::new()
                .title(t(I18nKey::CitationSettings, l))
                .item(switch_setting_item(
                    "citation-abbrev-switch",
                    |l| t(I18nKey::AbbreviateJournalInCitation, l).into(),
                    config_bool(|c| c.citation.abbreviate_journal),
                    set_config_bool(|c| &mut c.citation.abbreviate_journal),
                ))
        };

        // ── Proxy group ────────────────────────────────────────────

        let proxy_group = {
            SettingGroup::new()
                .title(t(I18nKey::NetworkProxySettings, l))
                .item(switch_setting_item(
                    "proxy-enable-switch",
                    |l| t(I18nKey::EnableProxyServer, l).into(),
                    config_bool(|c| c.proxy.enabled),
                    set_config_bool(|c| &mut c.proxy.enabled),
                ))
                .item(SettingItem::render(move |_, window, cx| {
                    struct ProxyState {
                        input: Entity<InputState>,
                        _sub: gpui::Subscription,
                    }
                    let enabled = cx.global::<ConfigStore>().proxy.enabled;
                    if !enabled {
                        return div().into_any_element();
                    }
                    let val = cx.global::<ConfigStore>().proxy.url.clone();
                    let state = window.use_keyed_state::<ProxyState>(
                        "proxy-url-input",
                        cx,
                        |window, cx| {
                            let input = cx.new(|cx| InputState::new(window, cx).default_value(val));
                            let _sub = cx.subscribe(&input, {
                                move |_, emitter, event: &InputEvent, cx| {
                                    if let InputEvent::Change = event {
                                        let v = emitter.read(cx).value();
                                        cx.update_global::<ConfigStore, _>(|store, _| {
                                            store.inner.proxy.url = v.into();
                                        });
                                    }
                                }
                            });
                            ProxyState { input, _sub }
                        },
                    );
                    let theme = cx.theme();
                    h_flex()
                        .gap_2()
                        .child(muted_input(&state.read(cx).input, theme).flex_grow(1.0))
                        .into_any_element()
                }))
        };

        // ── Assemble General page ──────────────────────────────────

        SettingPage::new(t(I18nKey::General, l))
            .icon(Icon::new(IconName::Settings))
            .group(
                SettingGroup::new()
                    .title(t(I18nKey::GeneralOptions, l))
                    .item(SettingItem::render({
                        let lang_select = self.lang_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::Language, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&lang_select).id("lang-select").w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        let theme_style_select = self.theme_style_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::ThemeStyle, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&theme_style_select)
                                            .id("theme-style-select")
                                            .w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        let ui_scale_select = self.ui_scale_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::UiScale, l)),
                                )
                                .child(div().w(rems(10.0)).child(
                                    Select::new(&ui_scale_select).id("ui-scale-select").w_full(),
                                ))
                        }
                    }))
                    .item(SettingItem::render({
                        let log_level_select = self.log_level_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::LogLevel, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&log_level_select)
                                            .id("log-level-select")
                                            .w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        let notif_level_select = self.notif_level_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::NotificationLevel, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&notif_level_select)
                                            .id("notif-level-select")
                                            .w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        move |_, _, cx| {
                            let l = lang(cx);
                            let theme = cx.theme();
                            let current_mode = config_str(|c| &c.ui.theme_mode)(cx);

                            let selected_ix = match current_mode.as_ref() {
                                "light" => 0,
                                "dark" => 1,
                                _ => 2,
                            };

                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::Appearance, l)),
                                )
                                .child(
                                    TabBar::new("theme-mode-tabs")
                                        .segmented()
                                        .p_1()
                                        .rounded_md()
                                        .bg(theme.muted)
                                        .selected_index(selected_ix)
                                        .on_click(|ix: &usize, _, cx| {
                                            let mode = match *ix {
                                                0 => "light",
                                                1 => "dark",
                                                _ => "system",
                                            };
                                            cx.update_global::<ConfigStore, _>(|store, _| {
                                                store.inner.ui.theme_mode = mode.to_string();
                                            });
                                        })
                                        .child(Tab::new().label(t(I18nKey::Light, l)))
                                        .child(Tab::new().label(t(I18nKey::Dark, l)))
                                        .child(Tab::new().label(t(I18nKey::System, l))),
                                )
                        }
                    })),
            )
            .group(library_group)
            .group(pdf_group)
            .group(citation_group)
            .group(proxy_group)
    }
}
