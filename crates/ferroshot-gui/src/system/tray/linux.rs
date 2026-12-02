//! Tray on Linux: a StatusNotifierItem served on D-Bus, as KDE, GNOME with the AppIndicator extension and others show it.

use super::{TrayEvent, icon, menu_entries};
use egui::Context;
use ferroshot_app::i18n::t;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct Tray {
    _handle: Handle<Item>,
    inbox: Receiver<TrayEvent>,
}

struct Item {
    events: Sender<TrayEvent>,
    ctx: Context,
    pixmap: Vec<ksni::Icon>,
}

impl Item {
    fn send(&self, event: TrayEvent) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn title(&self) -> String {
        t("app.name").into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pixmap.clone()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayEvent::Toggle);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        menu_entries()
            .into_iter()
            .map(|(entry, label)| {
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |item: &mut Self| item.send(entry)),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}

/// D-Bus wants ARGB, most significant byte first.
fn pixmap() -> Vec<ksni::Icon> {
    let Some(image) = icon() else {
        return Vec::new();
    };
    let data = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|px| [px[3], px[0], px[1], px[2]])
        .collect();
    vec![ksni::Icon {
        width: image.width as i32,
        height: image.height as i32,
        data,
    }]
}

impl Tray {
    pub fn new(ctx: &Context) -> Option<Self> {
        let (events, inbox) = channel();
        let item = Item {
            events,
            ctx: ctx.clone(),
            pixmap: pixmap(),
        };
        let handle = item
            .spawn()
            .map_err(|err| log::warn!("no tray icon: {err}"))
            .ok()?;
        Some(Self {
            _handle: handle,
            inbox,
        })
    }

    pub fn poll(&self) -> Vec<TrayEvent> {
        self.inbox.try_iter().collect()
    }
}
