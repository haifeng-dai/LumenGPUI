use super::super::MainWindow;
use components::IconName;
use gpui::WeakEntity;
use gpui::prelude::*;
use gpui_component::{
    ActiveTheme, Icon,
    menu::{PopupMenu, PopupMenuItem},
};
use i18n::{I18nKey, Language, t};

use super::danger_menu_item;

pub(super) fn build_attachment_menu(
    menu: PopupMenu,
    att_id: String,
    attachment_lit_data: Option<(String, bool, String)>,
    this_weak: WeakEntity<MainWindow>,
    lang: Language,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let mut menu = menu;
    let cached_lit_data = attachment_lit_data.clone();

    // 1. 更换文件
    let this_weak_clone = this_weak.clone();
    let att_id_change = att_id.clone();
    let cached_lit_data_clone = cached_lit_data.clone();
    menu = menu.item(
        PopupMenuItem::new(t(I18nKey::ReplaceFile, lang))
            .icon(Icon::new(IconName::Edit))
            .on_click(move |_, _window, cx| {
                if let Some(this) = this_weak_clone.upgrade() {
                    let app = this.read(cx).app.clone();
                    crate::actions::attachment::replace_attachment_file(
                        app,
                        att_id_change.clone(),
                        cached_lit_data_clone.clone(),
                        lang,
                        cx,
                    );
                    this.update(cx, |this, cx| this.close_menus(cx));
                }
            }),
    );

    // 1.5 在 Finder/Explorer 中显示
    if let Some((_, _, ref file_path)) = cached_lit_data {
        let path_clone = file_path.clone();
        let this_weak_ret = this_weak.clone();
        menu = menu.item(
            PopupMenuItem::new(t(I18nKey::OpenPath, lang))
                .icon(Icon::new(IconName::FolderOpen))
                .on_click(move |_, _window, cx| {
                    cx.reveal_path(std::path::Path::new(&path_clone));
                    if let Some(this) = this_weak_ret.upgrade() {
                        this.update(cx, |this, cx| this.close_menus(cx));
                    }
                }),
        );

        // 1.8 导出带批注 PDF
        if let Some((ref lit_id, _, _)) = cached_lit_data {
            let lit_id = lit_id.clone();
            let src_path = std::path::PathBuf::from(file_path);
            let att_id_export = att_id.clone();
            let this_weak_export = this_weak.clone();
            menu = menu.item(
                PopupMenuItem::new(t(I18nKey::Export, lang))
                    .icon(Icon::new(IconName::Download))
                    .on_click(move |_, _window, cx| {
                        if let Some(this) = this_weak_export.upgrade() {
                            let app = this.read(cx).app.clone();
                            crate::actions::attachment::export_annotated_pdf(
                                app,
                                lit_id.clone(),
                                att_id_export.clone(),
                                src_path.clone(),
                                lang,
                                cx,
                            );
                            this.update(cx, |this, cx| this.close_menus(cx));
                        }
                    }),
            );
        }
    }

    // 2. 删除附件
    let this_weak_clone = this_weak.clone();
    let att_id_delete = att_id.clone();
    menu = menu.item(
        danger_menu_item(
            cx.theme().danger,
            t(I18nKey::DeleteFile, lang),
            IconName::Trash,
        )
        .on_click(move |_, _window, cx| {
            if let Some(this) = this_weak_clone.upgrade() {
                let app = this.read(cx).app.clone();
                crate::actions::attachment::delete_attachment(&app, &att_id_delete);
                this.update(cx, |this, cx| this.close_menus(cx));
            }
        }),
    );
    menu
}
