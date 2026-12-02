//! The operating system side of the app: tray, global hotkeys, file dialogs and the second launch of the program.

use crate::command::{Command, global_texts};
use crate::system::dialogs::{Dialogs, Picked};
use crate::system::hotkeys::{self, Hotkeys};
use crate::system::tray::{Tray, TrayEvent};
use egui::Context;
use ferroshot_app::hotkey::HotkeyRegistry;
use ferroshot_app::instance::PrimaryInstance;
use ferroshot_app::workflow::Notice;
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const ACTIVATION_POLL: Duration = Duration::from_millis(200);

pub enum Event {
    /// The program was started a second time with these command line arguments.
    Activate(Vec<String>),
    Tray(TrayEvent),
    Hotkey(Command),
    Picked(Picked),
}

pub struct Shell {
    tray: Option<Tray>,
    hotkeys: Option<Hotkeys>,
    registry: HotkeyRegistry,
    dialogs: Dialogs,
    activations: Option<Receiver<Vec<String>>>,
}

impl Shell {
    /// No tray, no hotkeys, no second launch: what tests and a headless run need.
    pub fn detached(ctx: &Context) -> Self {
        Self {
            tray: None,
            hotkeys: None,
            registry: HotkeyRegistry::default(),
            dialogs: Dialogs::new(ctx.clone()),
            activations: None,
        }
    }

    /// Starts the tray, registers the global hotkeys of `keymap` and listens for second launches.
    pub fn start(
        ctx: &Context,
        instance: Option<PrimaryInstance>,
        keymap: &BTreeMap<String, String>,
    ) -> (Self, Vec<Notice>) {
        let mut shell = Self::detached(ctx);
        shell.tray = Tray::new(ctx);
        shell.hotkeys = start_hotkeys(ctx);
        shell.activations = instance.map(|instance| watch(ctx, instance));
        let notices = shell.rebind(keymap);
        (shell, notices)
    }

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn has_global_hotkeys(&self) -> bool {
        self.hotkeys.is_some()
    }

    pub fn dialogs(&self) -> &Dialogs {
        &self.dialogs
    }

    /// Registers the global hotkeys the keymap describes in place of the ones registered before.
    pub fn rebind(&mut self, keymap: &BTreeMap<String, String>) -> Vec<Notice> {
        let Some(hotkeys) = self.hotkeys.as_mut() else {
            return Vec::new();
        };
        self.registry.unregister_all(hotkeys);
        let (registry, issues) = HotkeyRegistry::from_keymap(&global_texts(keymap));
        let failures = registry.register_all(hotkeys);
        self.registry = registry;
        let issues = issues.iter().map(|(_, issue)| issue.message());
        let failures = failures.iter().map(|failure| failure.message());
        issues.chain(failures).map(Notice::error).collect()
    }

    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(activations) = &self.activations {
            events.extend(activations.try_iter().map(Event::Activate));
        }
        if let Some(tray) = &self.tray {
            events.extend(tray.poll().into_iter().map(Event::Tray));
        }
        if let Some(hotkeys) = &self.hotkeys {
            let ids = hotkeys.pressed();
            events.extend(
                ids.iter()
                    .filter_map(|id| Command::from_id(id))
                    .map(Event::Hotkey),
            );
        }
        events.extend(self.dialogs.poll().into_iter().map(Event::Picked));
        events
    }
}

fn start_hotkeys(ctx: &Context) -> Option<Hotkeys> {
    if hotkeys::unsupported_session() {
        return None;
    }
    Hotkeys::new(ctx)
        .map_err(|err| log::warn!("no global hotkeys: {err}"))
        .ok()
}

/// Nothing wakes the app when another launch connects, so a thread listens and wakes it.
fn watch(ctx: &Context, mut instance: PrimaryInstance) -> Receiver<Vec<String>> {
    let (activated, inbox) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(ACTIVATION_POLL);
            let launches = instance.take_activations();
            if launches.is_empty() {
                continue;
            }
            if launches
                .into_iter()
                .any(|args| activated.send(args).is_err())
            {
                return;
            }
            ctx.request_repaint();
        }
    });
    inbox
}
