use gpui::prelude::*;
use gpui::{AnyElement, App, FontWeight, Window, div, px};
use gpui_component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    dialog::Dialog,
    h_flex, v_flex,
};
use i18n::{I18nKey, Language, t};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) enum SyncSetupTarget {
    Database(String),
    WebDav(String),
}

/// 所有同步方向确认共用内部弹窗；Enter 和遮罩点击均不提交覆盖。
pub(crate) fn sync_setup_dialog(dialog: Dialog) -> Dialog {
    dialog
        .w(px(600.))
        .overlay_closable(false)
        .footer(div().hidden())
        .on_ok(|_, _, _| false)
}

pub(crate) fn sync_setup_content(
    target: SyncSetupTarget,
    error: Option<String>,
    direction: Option<bool>,
    lang: Language,
    on_confirm: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> AnyElement {
    let (label, mut title, description, mut local, mut remote) = match target {
        SyncSetupTarget::Database(label) => (
            label,
            I18nKey::DatabaseSyncNeedsSetup,
            I18nKey::DatabaseSyncSetupDescription,
            I18nKey::DatabaseSyncUseLocal,
            I18nKey::DatabaseSyncUseRemote,
        ),
        SyncSetupTarget::WebDav(label) => (
            label,
            I18nKey::WebDavSwitchTitle,
            I18nKey::WebDavSwitchDescription,
            I18nKey::WebDavSwitchUseLocal,
            I18nKey::WebDavSwitchUseRemote,
        ),
    };
    if direction.is_some() {
        title = I18nKey::SyncConfirmReplacement;
        local = I18nKey::SyncReplaceRemoteWithLocal;
        remote = I18nKey::SyncReplaceLocalWithRemote;
    }
    let theme = cx.theme().clone();
    let failed = error.is_some();
    let use_local = Rc::new(on_confirm);
    let use_remote = use_local.clone();
    v_flex()
        .w_full()
        .gap_4()
        .child(
            div()
                .pr_8()
                .font_weight(FontWeight::BOLD)
                .child(t(title, lang)),
        )
        .child(div().text_sm().child(label))
        .when(!failed, |el| {
            el.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t(description, lang)),
            )
        })
        .when_some(error, |el, error| {
            el.child(div().text_sm().text_color(theme.danger).child(error))
        })
        .child(
            h_flex()
                .flex_wrap()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("sync-setup-cancel")
                        .label(t(
                            if failed {
                                I18nKey::Close
                            } else {
                                I18nKey::Cancel
                            },
                            lang,
                        ))
                        .ghost()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(gpui_component::dialog::Cancel), cx);
                        }),
                )
                .when(!failed, |el| {
                    el.when(direction != Some(false), |el| {
                        el.child(
                            Button::new("sync-setup-local")
                                .label(t(local, lang))
                                .on_click(move |_, window, cx| use_local(true, window, cx)),
                        )
                    })
                    .when(direction != Some(true), |el| {
                        el.child(
                            Button::new("sync-setup-remote")
                                .label(t(remote, lang))
                                .on_click(move |_, window, cx| use_remote(false, window, cx)),
                        )
                    })
                }),
        )
        .into_any_element()
}
