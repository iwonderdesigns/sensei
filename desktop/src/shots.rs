//! Renders documentation screenshots of the real companion UI with fixture data.
use super::{App, Draft, MEMORY_SLOT, Mode, NOTE_SLOT, SIZE, Sender, recordings, style};
use eframe::egui::{self, ViewportCommand as Window};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

struct Scene {
    name: &'static str,
    app: App,
}

struct Capture {
    dir: PathBuf,
    scenes: Vec<Scene>,
    index: usize,
    settle: u8,
    requested: bool,
    error: Arc<Mutex<Option<String>>>,
}

impl Capture {
    fn write_png(&self, name: &str, image: &egui::ColorImage) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let path = self.dir.join(format!("{name}.png"));
        image::save_buffer(
            &path,
            image.as_raw(),
            image.width() as u32,
            image.height() as u32,
            image::ColorType::Rgba8,
        )
        .map_err(|e| format!("Failed to save {}: {e}", path.display()))
    }
}

impl eframe::App for Capture {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            if let Some(scene) = self.scenes.get(self.index)
                && let Err(err) = self.write_png(scene.name, &image)
            {
                *self.error.lock().unwrap() = Some(err);
                ctx.send_viewport_cmd(Window::Close);
                return;
            }
            self.index += 1;
            self.settle = 0;
            self.requested = false;
            if self.index >= self.scenes.len() {
                ctx.send_viewport_cmd(Window::Close);
                return;
            }
        }
        let Some(scene) = self.scenes.get_mut(self.index) else {
            ctx.send_viewport_cmd(Window::Close);
            return;
        };
        style::configure_context(
            ctx,
            Some(super::omarchy_theme::OmarchyTheme::screenshot_preview()),
        );
        ctx.input_mut(|input| input.pointer = Default::default());
        scene.app.draw_window(ctx, (16, 12), false);
        self.settle = self.settle.saturating_add(1);
        if self.settle >= 4 && !self.requested {
            self.requested = true;
            ctx.send_viewport_cmd(Window::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
    }
}

/// Render fixture screenshots of the companion into `dir`.
pub fn render(dir: &Path) -> eframe::Result {
    let dir = dir.to_path_buf();
    let error = Arc::new(Mutex::new(None::<String>));
    let capture_error = error.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_min_inner_size(SIZE)
            .with_max_inner_size(SIZE)
            .with_resizable(false)
            .with_decorations(false)
            .with_active(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Sensei Screenshots",
        options,
        Box::new(move |cc| {
            style::install_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Capture {
                dir,
                scenes: scenes(cc.egui_ctx.clone()),
                index: 0,
                settle: 0,
                requested: false,
                error: capture_error,
            }))
        }),
    )?;
    if let Some(message) = error.lock().unwrap().take() {
        return Err(eframe::Error::AppCreation(message.into()));
    }
    Ok(())
}

fn base_app(ctx: egui::Context, mode: Mode) -> App {
    let (tx, rx) = mpsc::channel();
    let mut app = App {
        tx: Sender(tx, Arc::new(Mutex::new(ctx))),
        rx,
        #[cfg(not(target_os = "linux"))]
        tray: None,
        _commands: None,
        theme: super::omarchy_theme::ThemeLoader::new(),
        #[cfg(target_os = "linux")]
        fonts: Default::default(),
        drafts: Default::default(),
        adding: [false; 2],
        mode,
        quick: false,
        level: None,
        recordings: recordings::Recordings::default(),
        notes: Default::default(),
        notes_for: "work".into(),
        note: None,
        note_error: false,
        note_manage: Default::default(),
        memories: Default::default(),
        memory_manage: Default::default(),
        secrets: Default::default(),
        markdown: Default::default(),
        focus: false,
        visible: true,
        quitting: false,
        ids: vec!["work".into(), "personal".into()],
        destination: "work".into(),
        loading: false,
        session: json!({"state": "idle", "available": true}),
        session_at: Instant::now(),
        pending: false,
        record_control: Default::default(),
        dismissed: None,
        poll: None,
        #[cfg(not(target_os = "linux"))]
        server_checked: Some(Instant::now()),
        replacing: false,
    };
    populate_recordings(&mut app);
    populate_notes(&mut app);
    populate_memories(&mut app);
    populate_secrets(&mut app);
    app
}

fn populate_recordings(app: &mut App) {
    app.recordings.list.requested = true;
    app.recordings.listed(Some(json!({
        "recordings": [
            {
                "id": 1,
                "name": "Weekly standup",
                "date": "Dec 10, 2026 · 09:15",
                "duration": 1520.0,
                "source": "system + microphone",
                "status": "complete",
                "missing": false,
                "transcript": true,
                "summary": true
            },
            {
                "id": 2,
                "name": "Mic check",
                "date": "Dec 9, 2026 · 11:15",
                "duration": 42.0,
                "source": "microphone",
                "status": "complete",
                "missing": false,
                "transcript": true,
                "summary": false
            },
            {
                "id": 3,
                "name": "sensei-2026-12-08-111500.wav",
                "date": "Dec 8, 2026 · 11:15",
                "duration": 185.0,
                "source": "system",
                "status": "complete",
                "missing": false,
                "transcript": false,
                "summary": false
            },
            {
                "id": 4,
                "name": "Interview take",
                "date": "Dec 5, 2026 · 14:15",
                "duration": 728.0,
                "source": "system + microphone",
                "status": "partial",
                "missing": false,
                "transcript": false,
                "summary": false
            }
        ]
    })));
    app.recordings.detailed(Some(json!({
        "id": 1,
        "path": "~/.config/sensei/recordings/sensei-2026-12-10-093000.wav",
        "size": 3_040_044,
        "metadata": [["project", "sensei"], ["topic", "weekly standup"]],
        "transcript": [
            {"start": 0.0, "end": 4.2, "text": "Let's start with the recording library."},
            {"start": 4.2, "end": 11.0, "text": "Secrets stay in 1Password, and the other computer pulls them."},
            {"start": 11.0, "end": 16.4, "text": "I'll open the transcript once this is saved."}
        ],
        "summary": "## Weekly standup\n\n- The recording library is ready for review.\n- Secrets stay in 1Password; the second computer pulls them when needed.\n- Next step: open the saved transcript and share the summary in Notes."
    })));
    app.recordings.show_summary();
}

fn populate_notes(app: &mut App) {
    app.notes.requested = true;
    app.notes.loaded(
        Some(vec![
            json!({"id": "week-review", "title": "Week review", "date": "Dec 11, 2026 · 11:30"}),
            json!({"id": "release-checklist", "title": "Release checklist", "date": "Dec 9, 2026 · 11:30"}),
            json!({"id": "design-sync", "title": "Design sync", "date": "Dec 7, 2026 · 11:30"}),
            json!({"id": "onboarding", "title": "Onboarding outline", "date": "Dec 3, 2026 · 11:30"}),
        ]),
        "",
    );
    app.note = Some(json!({
        "id": "week-review",
        "destination": "work",
        "title": "Week review",
        "date": "Dec 11, 2026 · 11:30",
        "markdown": "# Week review\n\n## Shipped\n- Added a search shortcut to the notes list.\n- Updated the onboarding guide with examples.\n\n## Next week\n- Try the new flow with a fresh workspace.\n- Share feedback at the Friday check-in."
    }));
}

fn populate_memories(app: &mut App) {
    app.memories.requested = true;
    app.memories.loaded(
        Some(vec![
            json!({
                "id": 1,
                "revision": 1,
                "text": "Prefers a one-sentence summary at the top of every pull request description.",
                "scope": null,
                "date": "Dec 15, 2026 · 11:42"
            }),
            json!({
                "id": 2,
                "revision": 1,
                "text": "Release notes are written in plain sentences, without emoji or marketing language.",
                "scope": "sensei",
                "date": "Dec 15, 2026 · 06:05"
            }),
            json!({
                "id": 3,
                "revision": 1,
                "text": "Secrets belong in the encrypted catalog, never in a new credential store entry.",
                "scope": "sensei",
                "date": "Dec 14, 2026 · 14:30"
            }),
            json!({
                "id": 4,
                "revision": 1,
                "text": "Runs cargo clippy with warnings as errors before opening a pull request.",
                "scope": null,
                "date": "Dec 13, 2026 · 04:12"
            }),
            json!({
                "id": 5,
                "revision": 1,
                "text": "Weekly standup recordings get the metadata key topic set to weekly standup.",
                "scope": "sensei",
                "date": "Dec 11, 2026 · 09:20"
            }),
        ]),
        "",
    );
    app.adding[MEMORY_SLOT] = false;
}

fn populate_secrets(app: &mut App) {
    app.secrets.fixture(
        json!({
            "connections": ["personal", "work"],
            "connection": "personal",
            "provider": "1Password",
            "items": [
                {
                    "id": "s1", "title": "Analytics API", "type": "login", "copy": "fields",
                    "labels": "project/analytics", "source": null, "host": "studio",
                    "date": "Dec 14, 2026 · 10:20"
                },
                {
                    "id": "s2", "title": "deploy-token", "type": "text", "copy": "text",
                    "labels": "project/sensei", "source": null, "host": "studio",
                    "date": "Dec 12, 2026 · 16:05"
                },
                {
                    "id": "s3", "title": "root-env", "type": "file", "copy": null,
                    "labels": "project/api", "source": "/Users/sam", "host": "studio",
                    "date": "Dec 9, 2026 · 08:45"
                },
                {
                    "id": "s4", "title": "signing-keys", "type": "folder", "copy": null,
                    "labels": "project/sensei", "source": "/Users/sam/keys", "host": "laptop",
                    "date": "Dec 2, 2026 · 13:30"
                }
            ]
        }),
        json!({
            "id": "s1",
            "fields": [
                {"id": "username", "name": "username"},
                {"id": "password", "name": "password"},
                {"id": "token", "name": "API.token"},
                {"id": "url", "name": "API.endpoint"}
            ]
        }),
    );
}

fn scenes(ctx: egui::Context) -> Vec<Scene> {
    let recordings = base_app(ctx.clone(), Mode::Recordings);
    let notes = base_app(ctx.clone(), Mode::Notes);
    let mut new_note = base_app(ctx.clone(), Mode::Notes);
    new_note.adding[NOTE_SLOT] = true;
    new_note.focus = true;
    new_note.drafts[NOTE_SLOT] = Draft {
        detail: "Release follow-up".into(),
        body: "## Next steps\n\n- Verify the signed archive checksums.\n- Share the release notes with the team.".into(),
        error: String::new(),
        saving: false,
    };
    let memories = base_app(ctx.clone(), Mode::Memories);
    let secrets = base_app(ctx, Mode::Secrets);
    vec![
        Scene {
            name: "recordings",
            app: recordings,
        },
        Scene {
            name: "notes",
            app: notes,
        },
        Scene {
            name: "new-note",
            app: new_note,
        },
        Scene {
            name: "memories",
            app: memories,
        },
        Scene {
            name: "secrets",
            app: secrets,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::omarchy_theme::{OmarchyTheme, Rgb};

    #[test]
    fn editing_survives_light_dark_and_fallback_redraws() {
        let ctx = egui::Context::default();
        style::install_fonts(&ctx);
        let mut app = base_app(ctx.clone(), Mode::Notes);
        app.adding[NOTE_SLOT] = true;
        app.focus = true;
        app.drafts[NOTE_SLOT].body = "Unsaved fixture note".into();
        let selected = app.notes.selected.clone();
        let dark = OmarchyTheme::screenshot_preview();
        let mut light = dark;
        light.dark = false;
        light.colors.background = Rgb::new(245, 242, 232);
        light.colors.foreground = Rgb::new(40, 40, 32);
        light.colors.lighter_background = Rgb::new(255, 253, 247);
        light.shell.bar_background = light.colors.background;
        light.shell.bar_text = light.colors.foreground;
        light.shell.font_size = 14.;
        for theme in [Some(dark), Some(light), None, Some(dark)] {
            style::configure_context(&ctx, theme);
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE.into())),
                    ..Default::default()
                },
                |ctx| {
                    assert!(app.draw_window(ctx, (16, 12), false).is_none());
                },
            );
            assert!(!output.shapes.is_empty());
            assert_eq!(app.drafts[NOTE_SLOT].body, "Unsaved fixture note");
            assert_eq!(app.notes.selected, selected);
            assert!(app.adding[NOTE_SLOT]);
            assert!(ctx.memory(|memory| memory.focused()).is_some());
        }
    }
}
