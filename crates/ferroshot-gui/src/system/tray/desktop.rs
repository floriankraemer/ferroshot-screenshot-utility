//! Tray on Windows and macOS.

use super::{TrayEvent, icon, menu_entries};
use egui::Context;
use ferroshot_app::i18n::t;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray {
    _icon: TrayIcon,
    inbox: Receiver<TrayEvent>,
}

impl Tray {
    pub fn new(ctx: &Context) -> Option<Self> {
        let (menu, ids) = build_menu()?;
        let (events, inbox) = channel();
        let (on_menu, on_icon) = (events.clone(), events);
        let (menu_ctx, icon_ctx) = (ctx.clone(), ctx.clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let found = ids.iter().find(|(id, _)| *id == event.id);
            if let Some((_, entry)) = found {
                let _ = on_menu.send(*entry);
                menu_ctx.request_repaint();
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if is_left_click(&event) {
                let _ = on_icon.send(TrayEvent::Toggle);
                icon_ctx.request_repaint();
            }
        }));
        let icon = build_icon(menu)?;
        Some(Self { _icon: icon, inbox })
    }

    pub fn poll(&self) -> Vec<TrayEvent> {
        self.inbox.try_iter().collect()
    }
}

fn is_left_click(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    )
}

fn build_menu() -> Option<(Menu, Vec<(MenuId, TrayEvent)>)> {
    let menu = Menu::new();
    let mut ids = Vec::new();
    for (entry, label) in menu_entries() {
        if matches!(entry, TrayEvent::Open) {
            menu.append(&PredefinedMenuItem::separator()).ok()?;
        }
        let item = MenuItem::new(label, true, None);
        menu.append(&item).ok()?;
        ids.push((item.id().clone(), entry));
    }
    Some((menu, ids))
}

fn build_icon(menu: Menu) -> Option<TrayIcon> {
    let image = icon()?;
    let icon = tray_icon::Icon::from_rgba(image.rgba, image.width, image.height).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(t("app.name"))
        .with_icon(icon)
        .build()
        .map_err(|err| log::warn!("no tray icon: {err}"))
        .ok()
}
