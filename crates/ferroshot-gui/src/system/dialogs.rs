//! Native file dialogs on their own thread, so a dialog never blocks the UI. Answers come back through `poll`.

use egui::Context;
use ferroshot_app::i18n::t;
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    SaveFolder(PathBuf),
    RecordingFolder(PathBuf),
    SaveAs(PathBuf),
    Program(PathBuf),
    Project(PathBuf),
}

pub struct Dialogs {
    ctx: Context,
    answers: Sender<Picked>,
    inbox: Receiver<Picked>,
}

impl Dialogs {
    pub fn new(ctx: Context) -> Self {
        let (answers, inbox) = channel();
        Self {
            ctx,
            answers,
            inbox,
        }
    }

    pub fn pick_save_folder(&self, start: &Path) {
        let dialog = FileDialog::new()
            .set_title(t("settings.save_dir"))
            .set_directory(start);
        self.ask(move || dialog.pick_folder().map(Picked::SaveFolder));
    }

    pub fn pick_recording_folder(&self, start: &Path) {
        let dialog = FileDialog::new()
            .set_title(t("record.settings.save_dir"))
            .set_directory(start);
        self.ask(move || dialog.pick_folder().map(Picked::RecordingFolder));
    }

    pub fn save_as(&self, folder: &Path, name: &str) {
        let dialog = FileDialog::new()
            .set_title(t("cmd.save_as"))
            .set_directory(folder)
            .set_file_name(name);
        self.ask(move || dialog.save_file().map(Picked::SaveAs));
    }

    pub fn pick_program(&self) {
        let dialog = FileDialog::new().set_title(t("cmd.open_with"));
        self.ask(move || dialog.pick_file().map(Picked::Program));
    }

    pub fn pick_project(&self, start: &Path) {
        let dialog = FileDialog::new()
            .set_title(t("command.open_project"))
            .set_directory(start)
            .add_filter(t("record.project_files"), &["ferroshot-project"]);
        self.ask(move || dialog.pick_file().map(Picked::Project));
    }

    pub fn poll(&self) -> Vec<Picked> {
        self.inbox.try_iter().collect()
    }

    fn ask(&self, run: impl FnOnce() -> Option<Picked> + Send + 'static) {
        let (ctx, answers) = (self.ctx.clone(), self.answers.clone());
        std::thread::spawn(move || {
            let Some(picked) = run() else {
                return;
            };
            let _ = answers.send(picked);
            ctx.request_repaint();
        });
    }
}
