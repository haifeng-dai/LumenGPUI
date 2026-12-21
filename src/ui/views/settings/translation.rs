use crate::app_state::config::ConfigStore;
use components::IconName;
use components::password_input;
use gpui::prelude::*;
use gpui::{AppContext, Entity, SharedString, div, rems};
use gpui_component::{
    ActiveTheme, Icon, h_flex,
    input::{InputEvent, InputState},
    label::Label,
    select::Select,
    setting::{SettingGroup, SettingItem, SettingPage},
};
use i18n::{I18nKey, t};
use services::app::MainApp;
use services::translation::TranslationAppService;
use std::sync::Arc;

use super::{SettingsWindow, lang};

impl SettingsWindow {
    pub(super) fn translation_page(
        &self,
        app: Arc<MainApp>,
        cx: &mut Context<Self>,
    ) -> SettingPage {
        let l = lang(cx);

        // Conditional API key input helper
        let api_key_field =
            |key_id: &'static str, label: &'static str, key_s: &'static str| -> SettingItem {
                let app = app.clone();
                SettingItem::render(move |_, window, cx| {
                    let engine = cx.global::<ConfigStore>().translation.engine.clone();
                    let show = TranslationAppService::engine_requires_key(&engine, key_s);
                    if !show {
                        return div().into_any_element();
                    }
                    struct KeyState {
                        input: Entity<InputState>,
                        _sub: gpui::Subscription,
                    }
                    let val: SharedString = app
                        .local_state
                        .read()
                        .unwrap()
                        .translation_keys
                        .get(key_s)
                        .cloned()
                        .unwrap_or_default()
                        .into();
                    let state = window.use_keyed_state::<KeyState>(
                        format!("tkey-{key_id}"),
                        cx,
                        |window, cx| {
                            let input = cx.new(|cx| {
                                InputState::new(window, cx).default_value(val).masked(true)
                            });
                            let app = app.clone();
                            let k = key_s.to_string();
                            let _sub = cx.subscribe(&input, {
                                move |_, emitter, event: &InputEvent, cx| {
                                    if let InputEvent::Change = event {
                                        let v = emitter.read(cx).value();
                                        let mut state = app.local_state.write().unwrap();
                                        state.translation_keys.insert(k.clone(), v.to_string());
                                    }
                                }
                            });
                            KeyState { input, _sub }
                        },
                    );
                    let theme = cx.theme();
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            Label::new(label)
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD),
                        )
                        .child(password_input(&state.read(cx).input, theme).w(rems(10.0)))
                        .into_any_element()
                })
            };

        SettingPage::new(t(I18nKey::TranslationSettingsTab, l))
            .icon(Icon::new(IconName::Globe))
            .group(
                SettingGroup::new()
                    .title(t(I18nKey::TranslationSettings, l))
                    .item(SettingItem::render({
                        let translation_engine_select = self.translation_engine_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::TranslationEngine, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&translation_engine_select)
                                            .id("translation-engine-select")
                                            .w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        let target_language_select = self.target_language_select.clone();
                        move |_, _, cx| {
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::TargetLanguage, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&target_language_select)
                                            .id("target-language-select")
                                            .w_full(),
                                    ),
                                )
                        }
                    }))
                    .item(SettingItem::render({
                        let app = app.clone();
                        let translation_ai_backend_select =
                            self.translation_ai_backend_select.clone();
                        move |_, _, cx| {
                            let engine = cx.global::<ConfigStore>().translation.engine.clone();
                            if engine != "ai" || app.ai_service.list_backends().is_empty() {
                                return div().into_any_element();
                            }
                            let l = lang(cx);
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(t(I18nKey::AiBackend, l)),
                                )
                                .child(
                                    div().w(rems(10.0)).child(
                                        Select::new(&translation_ai_backend_select)
                                            .id("translation-ai-active-select")
                                            .w_full(),
                                    ),
                                )
                                .into_any_element()
                        }
                    }))
                    .item(api_key_field("google", "Google API Key", "google"))
                    .item(api_key_field("niutrans", "NiuTrans API Key", "niutrans"))
                    .item(api_key_field("baidu", "Baidu API Key", "baidu"))
                    .item(api_key_field("youdao", "Youdao API Key", "youdao"))
                    .item(api_key_field("deepl", "DeepL API Key", "deepl")),
            )
    }
}
