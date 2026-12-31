use crate::markdown;
use crate::paths::data_dir_from_args;
use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use notebook::{Attachment, ListFilter, Note, Notebook, Store};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const AUTOSAVE_AFTER: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    All,
    Notebook(i64),
    Pinned,
    Trash,
}

pub fn run(args: &[String]) -> Result<(), String> {
    let data_dir = data_dir_from_args(args);
    let store = Store::open(&data_dir).map_err(|e| e.to_string())?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 760.0]).with_min_inner_size([420.0, 520.0]).with_title("Notebook"),
        ..Default::default()
    };
    eframe::run_native(
        "Notebook",
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(NotebookApp::new(store, data_dir)))
        }),
    )
    .map_err(|e| e.to_string())
}

struct NotebookApp {
    store: Store,
    data_dir: PathBuf,
    notebooks: Vec<Notebook>,
    notes: Vec<Note>,
    tags: Vec<notebook::TagCount>,
    view: View,
    tag_filter: Option<String>,
    search: String,
    selected: Option<i64>,
    title: String,
    body: String,
    tag_input: String,
    notebook_name: String,
    rename_notebook: Option<(i64, String)>,
    preview: bool,
    dirty: bool,
    last_edit: Option<Instant>,
    status: String,
    error: Option<String>,
    textures: HashMap<i64, egui::TextureHandle>,
    confirm_delete_notebook: Option<i64>,
}

impl NotebookApp {
    fn new(store: Store, data_dir: PathBuf) -> Self {
        let mut app = Self {
            store,
            data_dir,
            notebooks: Vec::new(),
            notes: Vec::new(),
            tags: Vec::new(),
            view: View::All,
            tag_filter: None,
            search: String::new(),
            selected: None,
            title: String::new(),
            body: String::new(),
            tag_input: String::new(),
            notebook_name: String::new(),
            rename_notebook: None,
            preview: false,
            dirty: false,
            last_edit: None,
            status: "Ready".into(),
            error: None,
            textures: HashMap::new(),
            confirm_delete_notebook: None,
        };
        app.reload();
        if let Some(first) = app.notes.first() {
            app.select(first.id);
        }
        app
    }

    fn filter(&self) -> ListFilter {
        ListFilter {
            notebook_id: match self.view {
                View::Notebook(id) => Some(id),
                _ => None,
            },
            tag: self.tag_filter.clone(),
            query: if self.search.trim().is_empty() { None } else { Some(self.search.clone()) },
            pinned_only: self.view == View::Pinned,
            trash: self.view == View::Trash,
        }
    }

    fn reload(&mut self) {
        match self.store.list_notebooks() {
            Ok(v) => self.notebooks = v,
            Err(e) => self.error = Some(e.to_string()),
        }
        match self.store.list_notes(&self.filter()) {
            Ok(v) => self.notes = v,
            Err(e) => self.error = Some(e.to_string()),
        }
        match self.store.list_tags() {
            Ok(v) => self.tags = v,
            Err(e) => self.error = Some(e.to_string()),
        }
        if let Some(id) = self.selected
            && !self.notes.iter().any(|n| n.id == id)
        {
            self.selected = None;
            self.title.clear();
            self.body.clear();
            self.dirty = false;
        }
    }

    fn select(&mut self, id: i64) {
        if self.dirty {
            self.save_now();
        }
        match self.store.note(id) {
            Ok(note) => {
                self.selected = Some(note.id);
                self.title = note.title;
                self.body = note.body;
                self.dirty = false;
                self.last_edit = None;
                self.textures.clear();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_edit = Some(Instant::now());
        self.status = "Unsaved changes".into();
    }

    fn save_now(&mut self) {
        let Some(id) = self.selected else { return };
        if self.view == View::Trash {
            return;
        }
        match self.store.update_note(id, &self.title, &self.body) {
            Ok(_) => {
                self.dirty = false;
                self.last_edit = None;
                self.status = format!("Saved {}", Local::now().format("%H:%M:%S"));
                self.reload();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn maybe_autosave(&mut self) {
        if self.dirty
            && let Some(at) = self.last_edit
            && at.elapsed() >= AUTOSAVE_AFTER
        {
            self.save_now();
        }
    }
}

impl eframe::App for NotebookApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.maybe_autosave();
        if self.dirty {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command) {
            self.save_now();
        }
        if ui.input(|i| i.key_pressed(egui::Key::N) && i.modifiers.command) {
            self.new_note();
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("Notebook");
                ui.add_space(12.0);
                let search = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search all notes").desired_width(280.0));
                if search.changed() {
                    if self.dirty {
                        self.save_now();
                    }
                    self.reload();
                }
                if ui.button("New note").clicked() {
                    self.new_note();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&self.status).small().weak());
                });
            });
            ui.add_space(4.0);
        });

        let narrow = ui.available_width() < 820.0;
        if narrow {
            self.narrow_layout(ui);
        } else {
            self.wide_layout(ui);
        }

        if let Some(err) = self.error.clone() {
            egui::Window::new("Something went wrong").collapsible(false).show(ui.ctx(), |ui| {
                ui.label(err);
                if ui.button("OK").clicked() {
                    self.error = None;
                }
            });
        }

        if let Some(id) = self.confirm_delete_notebook {
            egui::Window::new("Delete notebook?").collapsible(false).show(ui.ctx(), |ui| {
                ui.label("Notes in this notebook will move to the trash. You can restore them later.");
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        match self.store.delete_notebook(id) {
                            Ok(()) => {
                                self.view = View::All;
                                self.confirm_delete_notebook = None;
                                self.reload();
                            }
                            Err(e) => {
                                self.error = Some(e.to_string());
                                self.confirm_delete_notebook = None;
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete_notebook = None;
                    }
                });
            });
        }
    }

    fn on_exit(&mut self) {
        if self.dirty {
            self.save_now();
        }
    }
}

impl NotebookApp {
    fn wide_layout(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("notebooks")
            .resizable(true)
            .default_size(240.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(247, 246, 242)).inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                self.sidebar(ui);
            });
        egui::Panel::left("notes")
            .resizable(true)
            .default_size(280.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(247, 246, 242)).inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                self.note_list(ui);
            });
        egui::CentralPanel::default().show(ui, |ui| {
            self.editor(ui);
        });
    }

    fn narrow_layout(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("narrow-nav").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(self.view == View::All, "All notes").clicked() {
                    self.view = View::All;
                    self.reload();
                }
                if ui.selectable_label(self.view == View::Pinned, "Pinned").clicked() {
                    self.view = View::Pinned;
                    self.reload();
                }
                if ui.selectable_label(self.view == View::Trash, "Trash").clicked() {
                    self.view = View::Trash;
                    self.reload();
                }
                for nb in self.notebooks.clone() {
                    if ui.selectable_label(self.view == View::Notebook(nb.id), &nb.name).clicked() {
                        self.view = View::Notebook(nb.id);
                        self.reload();
                    }
                }
            });
        });
        if self.selected.is_some() {
            egui::CentralPanel::default().show(ui, |ui| {
                if ui.button("← Notes").clicked() {
                    if self.dirty {
                        self.save_now();
                    }
                    self.selected = None;
                }
                self.editor(ui);
            });
        } else {
            egui::CentralPanel::default().show(ui, |ui| {
                self.note_list(ui);
            });
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(RichText::new("Library").small().weak());
        if ui.selectable_label(self.view == View::All && self.tag_filter.is_none(), "All notes").clicked() {
            self.view = View::All;
            self.tag_filter = None;
            self.reload();
        }
        if ui.selectable_label(self.view == View::Pinned, "Pinned").clicked() {
            self.view = View::Pinned;
            self.reload();
        }
        if ui.selectable_label(self.view == View::Trash, "Trash").clicked() {
            self.view = View::Trash;
            self.reload();
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Notebooks").small().weak());
        for nb in self.notebooks.clone() {
            ui.horizontal(|ui| {
                if ui.selectable_label(self.view == View::Notebook(nb.id), &nb.name).clicked() {
                    self.view = View::Notebook(nb.id);
                    self.reload();
                }
                if ui.small_button("Rename").clicked() {
                    self.rename_notebook = Some((nb.id, nb.name.clone()));
                }
                if ui.small_button("Delete").clicked() {
                    self.confirm_delete_notebook = Some(nb.id);
                }
            });
        }
        if let Some((id, mut name)) = self.rename_notebook.clone() {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut name);
                if ui.button("Save").clicked() {
                    match self.store.rename_notebook(id, &name) {
                        Ok(_) => {
                            self.rename_notebook = None;
                            self.reload();
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.rename_notebook = None;
                }
            });
            if let Some((_, current)) = self.rename_notebook.as_mut() {
                *current = name;
            }
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.notebook_name).hint_text("New notebook").desired_width(120.0));
            if ui.button("Add").clicked() {
                match self.store.create_notebook(&self.notebook_name) {
                    Ok(nb) => {
                        self.notebook_name.clear();
                        self.view = View::Notebook(nb.id);
                        self.reload();
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        });

        ui.add_space(10.0);
        ui.label(RichText::new("Tags").small().weak());
        if ui.selectable_label(self.tag_filter.is_none(), "Any tag").clicked() {
            self.tag_filter = None;
            self.reload();
        }
        for tag in self.tags.clone() {
            let label = format!("{} ({})", tag.name, tag.count);
            if ui.selectable_label(self.tag_filter.as_deref() == Some(tag.name.as_str()), label).clicked() {
                self.tag_filter = Some(tag.name);
                self.reload();
            }
        }

        ui.add_space(12.0);
        ui.label(RichText::new(format!("Saved in {}", self.data_dir.display())).small().weak());
        if self.view == View::Trash && ui.button("Empty trash").clicked() {
            match self.store.empty_trash() {
                Ok(_) => self.reload(),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }

    fn note_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let heading = match self.view {
            View::All => "All notes",
            View::Pinned => "Pinned",
            View::Trash => "Trash",
            View::Notebook(id) => self.notebooks.iter().find(|n| n.id == id).map(|n| n.name.as_str()).unwrap_or("Notebook"),
        };
        ui.heading(heading);
        if let Some(tag) = &self.tag_filter {
            ui.label(format!("Tag: {tag}"));
        }
        ui.label(RichText::new(format!("{} notes, newest first", self.notes.len())).small().weak());
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.notes.is_empty() {
                ui.label("No notes here yet.");
            }
            for note in self.notes.clone() {
                let selected = self.selected == Some(note.id);
                let title = if note.title.trim().is_empty() { "Untitled" } else { note.title.as_str() };
                let pin = if note.pinned { "Pinned · " } else { "" };
                let snippet = snippet(&note.body);
                let frame = Frame::new()
                    .fill(if selected { Color32::from_rgb(232, 240, 232) } else { Color32::TRANSPARENT })
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .stroke(if selected { Stroke::new(1.0, Color32::from_rgb(70, 120, 80)) } else { Stroke::NONE });
                let response = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(format!("{pin}{title}")).strong());
                    if !snippet.is_empty() {
                        ui.label(RichText::new(snippet).small().weak());
                    }
                    ui.label(RichText::new(format!("Updated {}", pretty_time(&note.updated_at))).small().weak());
                    if !note.tags.is_empty() {
                        ui.label(RichText::new(note.tags.join(" · ")).small());
                    }
                });
                if response.response.interact(egui::Sense::click()).clicked() {
                    self.select(note.id);
                }
                ui.add_space(4.0);
            }
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else {
            ui.centered_and_justified(|ui| {
                ui.label("Select a note, or create a new one.");
            });
            return;
        };
        let note = match self.store.note(id) {
            Ok(n) => n,
            Err(e) => {
                ui.label(e.to_string());
                return;
            }
        };

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if note.trashed {
                if ui.button("Restore").clicked() {
                    match self.store.restore_note(id) {
                        Ok(_) => {
                            self.view = View::All;
                            self.reload();
                            self.select(id);
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if ui.button("Delete forever").clicked() {
                    match self.store.delete_forever(id) {
                        Ok(()) => {
                            self.selected = None;
                            self.reload();
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            } else {
                let pin_label = if note.pinned { "Unpin" } else { "Pin" };
                if ui.button(pin_label).clicked() {
                    let _ = self.store.set_pinned(id, !note.pinned);
                    self.reload();
                }
                if ui.button("Move to trash").clicked() {
                    if self.dirty {
                        self.save_now();
                    }
                    let _ = self.store.trash_note(id);
                    self.selected = None;
                    self.reload();
                }
                if ui.button("Attach file").clicked() {
                    self.attach_file(id);
                }
                ui.checkbox(&mut self.preview, "Preview");
                egui::ComboBox::from_id_salt("move-notebook").selected_text(notebook_name(&self.notebooks, note.notebook_id)).show_ui(ui, |ui| {
                    for nb in self.notebooks.clone() {
                        if ui.selectable_label(nb.id == note.notebook_id, &nb.name).clicked() {
                            if self.dirty {
                                self.save_now();
                            }
                            let _ = self.store.move_note(id, nb.id);
                            self.reload();
                        }
                    }
                });
            }
        });

        ui.label(RichText::new(format!("Created {}   ·   Updated {}", pretty_time(&note.created_at), pretty_time(&note.updated_at))).small().weak());

        if note.trashed {
            ui.heading(if note.title.is_empty() { "Untitled" } else { &note.title });
            egui::ScrollArea::vertical().show(ui, |ui| {
                markdown::preview(ui, &note.body);
            });
            return;
        }

        let title_edit = ui.add(egui::TextEdit::singleline(&mut self.title).hint_text("Title").desired_width(f32::INFINITY).font(egui::TextStyle::Heading));
        if title_edit.changed() {
            self.mark_dirty();
        }

        ui.horizontal(|ui| {
            ui.label("Tags:");
            for tag in note.tags.clone() {
                if ui.button(format!("{tag} ×")).clicked() {
                    let _ = self.store.remove_tag(id, &tag);
                    self.reload();
                }
            }
            let tag_edit = ui.add(egui::TextEdit::singleline(&mut self.tag_input).hint_text("Add a tag").desired_width(120.0));
            if (ui.button("Add tag").clicked() || (tag_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))) && !self.tag_input.trim().is_empty()
            {
                match self.store.add_tag(id, &self.tag_input) {
                    Ok(_) => {
                        self.tag_input.clear();
                        self.reload();
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        });

        self.attachments_ui(ui, id);

        ui.separator();
        if self.preview {
            egui::ScrollArea::vertical().show(ui, |ui| {
                markdown::preview(ui, &self.body);
            });
        } else {
            let body = ui.add(
                egui::TextEdit::multiline(&mut self.body)
                    .hint_text("Write in Markdown. Changes save by themselves.")
                    .desired_width(f32::INFINITY)
                    .desired_rows(24)
                    .lock_focus(true),
            );
            if body.changed() {
                self.mark_dirty();
            }
        }
    }

    fn attachments_ui(&mut self, ui: &mut egui::Ui, note_id: i64) {
        let attachments = self.store.list_attachments(note_id).unwrap_or_default();
        if attachments.is_empty() {
            return;
        }
        ui.label(RichText::new("Attachments").small().weak());
        for attachment in attachments {
            ui.horizontal(|ui| {
                ui.label(&attachment.filename);
                if ui.button("Open").clicked() {
                    let path = self.store.attachment_path(&attachment);
                    if let Err(e) = craft_anything_platform::process::open_path(&path) {
                        self.error = Some(e.to_string());
                    }
                }
                if ui.button("Remove").clicked() {
                    let _ = self.store.remove_attachment(attachment.id);
                    self.textures.remove(&attachment.id);
                }
            });
            if is_image(&attachment) {
                self.show_image(ui, &attachment);
            }
        }
    }

    fn show_image(&mut self, ui: &mut egui::Ui, attachment: &Attachment) {
        if !self.textures.contains_key(&attachment.id) {
            let path = self.store.attachment_path(attachment);
            if let Ok(bytes) = std::fs::read(&path)
                && let Ok(img) = image::load_from_memory(&bytes)
            {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                let handle = ui.ctx().load_texture(format!("att-{}", attachment.id), color, egui::TextureOptions::LINEAR);
                self.textures.insert(attachment.id, handle);
            }
        }
        if let Some(tex) = self.textures.get(&attachment.id) {
            let max_w = ui.available_width().min(480.0);
            let size = tex.size_vec2();
            let scale = (max_w / size.x).min(1.0);
            ui.add(egui::Image::new((tex.id(), size * scale)));
        }
    }

    fn attach_file(&mut self, note_id: i64) {
        if let Some(path) = rfd::FileDialog::new().set_title("Attach a file").pick_file() {
            match self.store.add_attachment(note_id, &path) {
                Ok(_) => {
                    self.status = "File attached".into();
                    self.reload();
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }

    fn new_note(&mut self) {
        if self.dirty {
            self.save_now();
        }
        let notebook_id = match self.view {
            View::Notebook(id) => id,
            _ => self.notebooks.first().map(|n| n.id).unwrap_or(1),
        };
        match self.store.create_note(notebook_id, "Untitled", "") {
            Ok(note) => {
                if self.view == View::Trash || self.view == View::Pinned {
                    self.view = View::All;
                }
                self.reload();
                self.select(note.id);
                self.status = "New note".into();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = Color32::from_rgb(247, 246, 242);
    visuals.window_fill = Color32::from_rgb(252, 251, 248);
    visuals.override_text_color = Some(Color32::from_rgb(32, 36, 34));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.selection.bg_fill = Color32::from_rgb(70, 120, 80);
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 6.0);
    });
}

fn snippet(body: &str) -> String {
    let flat: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 80 { flat } else { flat.chars().take(80).collect::<String>() + "…" }
}

fn pretty_time(rfc: &str) -> String {
    DateTime::parse_from_rfc3339(rfc).map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|_| rfc.to_string())
}

fn notebook_name(notebooks: &[Notebook], id: i64) -> String {
    notebooks.iter().find(|n| n.id == id).map(|n| n.name.clone()).unwrap_or_else(|| "Notebook".into())
}

fn is_image(attachment: &Attachment) -> bool {
    let name = attachment.filename.to_ascii_lowercase();
    name.ends_with(".png") || name.ends_with(".jpg") || name.ends_with(".jpeg") || name.ends_with(".gif") || name.ends_with(".webp")
}
