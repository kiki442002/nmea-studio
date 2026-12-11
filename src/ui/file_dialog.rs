use egui::{RichText, ScrollArea};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ui::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDialogMode {
    Closed,
    SaveProject,
    LoadProject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

/// Outcome returned by [`ProjectFileDialog::draw`] when the user confirms an action.
pub enum FileDialogAction {
    None,
    Save(String),
    Load(String),
}

#[derive(Debug, Clone)]
pub struct ProjectFileDialog {
    pub mode: FileDialogMode,
    pub current_dir: String,
    pub file_name: String,
    pub entries: Vec<DirEntryItem>,
    pub error_message: String,
}

impl Default for ProjectFileDialog {
    fn default() -> Self {
        let cwd = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .to_string_lossy()
            .to_string();
        let mut dlg = Self {
            mode: FileDialogMode::Closed,
            current_dir: cwd,
            file_name: "nmea_studio_preset.json".to_string(),
            entries: Vec::new(),
            error_message: String::new(),
        };
        dlg.refresh_entries();
        dlg
    }
}

impl ProjectFileDialog {
    pub fn open_save(&mut self, current_path: &str) {
        self.apply_initial_path(current_path);
        self.mode = FileDialogMode::SaveProject;
        self.error_message.clear();
        self.refresh_entries();
    }

    pub fn open_load(&mut self, current_path: &str) {
        self.apply_initial_path(current_path);
        self.mode = FileDialogMode::LoadProject;
        self.error_message.clear();
        self.refresh_entries();
    }

    fn apply_initial_path(&mut self, current_path: &str) {
        let p = Path::new(current_path);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() && parent.exists() {
                self.current_dir = parent.to_string_lossy().to_string();
            }
        }
        if let Some(fname) = p.file_name() {
            if !fname.is_empty() {
                self.file_name = fname.to_string_lossy().to_string();
            }
        }
    }

    pub fn refresh_entries(&mut self) {
        self.entries.clear();
        let Ok(read_dir) = fs::read_dir(&self.current_dir) else {
            return;
        };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dirs.push(DirEntryItem {
                    name,
                    path: path.to_string_lossy().to_string(),
                    is_dir: true,
                });
            } else if name.to_lowercase().ends_with(".json") {
                files.push(DirEntryItem {
                    name,
                    path: path.to_string_lossy().to_string(),
                    is_dir: false,
                });
            }
        }
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.entries.extend(dirs);
        self.entries.extend(files);
    }

    pub fn navigate_up(&mut self) {
        let p = Path::new(&self.current_dir);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                self.current_dir = parent.to_string_lossy().to_string();
                self.refresh_entries();
            }
        }
    }

    pub fn navigate_to(&mut self, dir_path: &str) {
        if Path::new(dir_path).is_dir() {
            self.current_dir = dir_path.to_string();
            self.error_message.clear();
            self.refresh_entries();
        }
    }

    pub fn resolved_file_path(&self) -> String {
        let trimmed = self.file_name.trim();
        let fname = if self.mode == FileDialogMode::SaveProject
            && !trimmed.to_lowercase().ends_with(".json")
        {
            format!("{}.json", if trimmed.is_empty() { "preset" } else { trimmed })
        } else {
            trimmed.to_string()
        };
        Path::new(&self.current_dir)
            .join(fname)
            .to_string_lossy()
            .to_string()
    }

    pub fn draw(&mut self, ctx: &egui::Context, project_name: &mut String) -> FileDialogAction {
        if self.mode == FileDialogMode::Closed {
            return FileDialogAction::None;
        }

        let is_save = self.mode == FileDialogMode::SaveProject;
        let title = if is_save {
            "💾 Save Project / Preset (.json)"
        } else {
            "📂 Load Project / Preset (.json)"
        };

        let mut close_requested = false;
        let mut trigger_confirm = false;
        let mut native_chosen: Option<String> = None;
        let mut navigate_to_dir: Option<String> = None;
        let mut navigate_up = false;

        egui::Window::new(title)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .default_height(420.0)
            .min_width(360.0)
            .min_height(280.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let pal = ThemePalette::from_ui(ui);
                Self::draw_quick_locations(
                    ui,
                    is_save,
                    &self.current_dir,
                    &self.file_name,
                    &mut navigate_to_dir,
                    &mut native_chosen,
                );
                ui.separator();

                ui.horizontal(|ui| {
                    if ui.button("⬆ Parent").clicked() {
                        navigate_up = true;
                    }
                    ui.label("Folder:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.current_dir)
                            .desired_width((ui.available_width() - 48.0).max(120.0)),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.refresh_entries();
                    }
                    if ui.button("🔄").clicked() {
                        self.refresh_entries();
                    }
                });

                if is_save {
                    ui.horizontal(|ui| {
                        ui.label("Preset Title:");
                        ui.text_edit_singleline(project_name);
                    });
                }

                ui.add_space(4.0);
                self.draw_entries_list(ui, &pal, &mut navigate_to_dir, &mut trigger_confirm);

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("File Name (.json):");
                    let resp = ui.text_edit_singleline(&mut self.file_name);
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        trigger_confirm = true;
                    }
                });

                let full_target = self.resolved_file_path();
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Target Path: {}", full_target))
                            .small()
                            .monospace()
                            .color(pal.text_muted),
                    )
                    .truncate(),
                );

                if !self.error_message.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("⚠ {}", self.error_message)).color(pal.danger),
                        )
                        .truncate(),
                    );
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let confirm_label = if is_save {
                        "💾 Save Preset Here"
                    } else {
                        "📂 Load Selected Preset"
                    };
                    if ui.button(RichText::new(confirm_label).strong()).clicked() {
                        trigger_confirm = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close_requested = true;
                    }
                });
            });

        if navigate_up {
            self.navigate_up();
        }
        if let Some(dir) = navigate_to_dir {
            self.navigate_to(&dir);
        }
        if close_requested {
            self.mode = FileDialogMode::Closed;
            return FileDialogAction::None;
        }
        if let Some(path) = native_chosen {
            return if is_save {
                FileDialogAction::Save(path)
            } else {
                FileDialogAction::Load(path)
            };
        }
        if trigger_confirm {
            let target = self.resolved_file_path();
            return if is_save {
                FileDialogAction::Save(target)
            } else {
                FileDialogAction::Load(target)
            };
        }
        FileDialogAction::None
    }

    fn draw_quick_locations(
        ui: &mut egui::Ui,
        is_save: bool,
        current_dir: &str,
        file_name: &str,
        navigate_to_dir: &mut Option<String>,
        native_chosen: &mut Option<String>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Quick Locations:");
            if let Ok(cwd) = std::env::current_dir() {
                if ui.small_button("📁 Workspace").clicked() {
                    *navigate_to_dir = Some(cwd.to_string_lossy().to_string());
                }
            }
            if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
                if ui.small_button("🏠 Home").clicked() {
                    *navigate_to_dir = Some(home.clone());
                }
                let desktop = Path::new(&home).join("Desktop");
                if desktop.is_dir() && ui.small_button("Desktop").clicked() {
                    *navigate_to_dir = Some(desktop.to_string_lossy().to_string());
                }
                let docs = Path::new(&home).join("Documents");
                if docs.is_dir() && ui.small_button("Documents").clicked() {
                    *navigate_to_dir = Some(docs.to_string_lossy().to_string());
                }
            }
            ui.separator();
            if ui.button("📂 Browse via Native OS Window...").clicked() {
                *native_chosen = pick_native_file_dialog(is_save, current_dir, file_name);
            }
        });
    }

    fn draw_entries_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        navigate_to_dir: &mut Option<String>,
        trigger_confirm: &mut bool,
    ) {
        egui::Frame::group(ui.style())
            .fill(pal.card_fill)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("file_dialog_entries_scroll")
                    .max_height(200.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.entries.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No subdirectories or .json preset files in this folder.",
                                )
                                .color(pal.text_muted),
                            );
                        }
                        for item in &self.entries {
                            if item.is_dir {
                                if ui
                                    .selectable_label(
                                        false,
                                        RichText::new(format!("📁 {}/", item.name))
                                            .color(pal.accent),
                                    )
                                    .clicked()
                                {
                                    *navigate_to_dir = Some(item.path.clone());
                                }
                            } else {
                                let is_sel = self.file_name == item.name;
                                let resp = ui.selectable_label(
                                    is_sel,
                                    RichText::new(format!("📄 {}", item.name))
                                        .color(pal.text_primary)
                                        .monospace(),
                                );
                                if resp.clicked() {
                                    self.file_name = item.name.clone();
                                }
                                if resp.double_clicked() {
                                    self.file_name = item.name.clone();
                                    *trigger_confirm = true;
                                }
                            }
                        }
                    });
            });
    }
}

/// Optional helper to invoke the native OS file picker (macOS Finder, Linux zenity, Windows PowerShell).
pub fn pick_native_file_dialog(save: bool, initial_dir: &str, default_name: &str) -> Option<String> {
    if cfg!(target_os = "macos") {
        let script = if save {
            format!(
                "POSIX path of (choose file name with prompt \"Save NMEA Studio Preset (.json)\" default name \"{}\" default location (POSIX file \"{}\"))",
                default_name.replace('"', ""),
                initial_dir.replace('"', "")
            )
        } else {
            format!(
                "POSIX path of (choose file with prompt \"Load NMEA Studio Preset (.json)\" default location (POSIX file \"{}\"))",
                initial_dir.replace('"', "")
            )
        };
        return run_picker_command(Command::new("osascript").arg("-e").arg(&script));
    }
    if cfg!(target_os = "linux") {
        let mut cmd = Command::new("zenity");
        cmd.arg("--file-selection")
            .arg("--title=NMEA Studio Preset")
            .arg("--file-filter=*.json");
        if save {
            cmd.arg("--save").arg("--confirm-overwrite");
        }
        return run_picker_command(&mut cmd);
    }
    if cfg!(target_os = "windows") {
        let dialog_class = if save {
            "System.Windows.Forms.SaveFileDialog"
        } else {
            "System.Windows.Forms.OpenFileDialog"
        };
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object {}; $d.Filter = 'JSON Preset (*.json)|*.json|All Files (*.*)|*.*'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}",
            dialog_class
        );
        return run_picker_command(
            Command::new("powershell")
                .arg("-NoProfile")
                .arg("-Command")
                .arg(&ps),
        );
    }
    None
}

fn run_picker_command(cmd: &mut Command) -> Option<String> {
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() { None } else { Some(path) }
}
