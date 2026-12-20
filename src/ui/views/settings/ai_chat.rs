use components::IconName;
use components::muted_textarea;
use gpui::prelude::*;
use gpui::{AppContext, Entity, SharedString, div, rems};
use gpui_component::{
    ActiveTheme, Icon, h_flex,
    input::{InputEvent, TextareaState},
    select::Select,
    setting::{SettingGroup, SettingItem, SettingPage},
};
use i18n::{I18nKey, t};
use services::app::MainApp;
use std::sync::Arc;

use super::{SettingsWindow, lang};

impl SettingsWindow {
    pub(super) fn ai_chat_page(&self, app: Arc<MainApp>, cx: &mut Context<Self>) -> SettingPage {
        let l = lang(cx);
        let has_ai_backends = !app.ai_service.list_backends().is_empty();

        // System prompt textarea
        let sys_prompt = {
            let app = app.clone();
            SettingItem::render(move |_, window, cx| {
                struct PromptState {
                    input: Entity<TextareaState>,
                    _sub: gpui::Subscription,
                }
                let val: SharedString = app
                    .local_state
                    .read()
                    .unwrap()
                    .translation_keys
                    .get("chat.default_system_prompt")
                    .cloned()
                    .unwrap_or_default()
                    .into();
                let state =
                    window.use_keyed_state::<PromptState>("chat-sys-prompt", cx, |window, cx| {
                        let input = cx.new(|cx| TextareaState::new(window, cx).default_value(val));
                        let app = app.clone();
                        let _sub = cx.subscribe(&input, {
                            move |_, emitter, event: &InputEvent, cx| {
                                if let InputEvent::Change = event {
                                    let v = emitter.read(cx).value();
                                    let mut state = app.local_state.write().unwrap();
                                    state
                                        .translation_keys
                                        .insert("chat.default_system_prompt".into(), v.to_string());
                                }
                            }
                        });
                        PromptState { input, _sub }
                    });
                let theme = cx.theme();
                let input = &state.read(cx).input;
                muted_textarea(input, theme).into_any_element()
            })
        };

        let mut base = SettingPage::new(t(I18nKey::AiChatSettingsTab, l))
            .icon(Icon::new(IconName::BookOpen))
            .group(
                SettingGroup::new()
                    .title(t(I18nKey::DefaultSystemPrompt, l))
                    .item(sys_prompt),
            );

        if has_ai_backends {
            let chat_ai_backend_select = self.chat_ai_backend_select.clone();
            base = base.group(
                SettingGroup::new()
                    .title(t(I18nKey::BackendSelection, l))
                    .item(SettingItem::render(move |_, _, cx| {
                        let l = lang(cx);
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(t(I18nKey::ActiveBackend, l)),
                            )
                            .child(
                                div().w(rems(10.0)).child(
                                    Select::new(&chat_ai_backend_select)
                                        .id("chat-ai-active-select")
                                        .w_full(),
                                ),
                            )
                    })),
            );
        }

        base
    }
}
