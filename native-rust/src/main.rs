mod ash;
mod assets;
mod breath;
mod face;
mod habits;
mod hands;
mod lighting;
mod logic;
mod model;
mod particles;
mod phone;
mod picking;
mod renderer;
mod settings;
mod street;
mod tail;
mod traffic;

use logic::Logic;
use renderer::Renderer;
use settings::SettingsStore;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

struct App {
    root: PathBuf,
    renderer: Option<Renderer>,
    logic: Logic,
    settings: Option<SettingsStore>,
    last_frame: Instant,
    next_frame: Instant,
    last_title: u32,
    failure: Option<anyhow::Error>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Smoke with Me · GLB / Rust")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.failure = Some(anyhow::Error::new(error).context("creating window"));
                event_loop.exit();
                return;
            }
        };
        match pollster::block_on(Renderer::new(window, &self.root)) {
            Ok(renderer) => self.renderer = Some(renderer),
            Err(error) => {
                self.failure = Some(error.context("starting renderer"));
                event_loop.exit();
            }
        }
        self.last_frame = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        if id != renderer.window.id() {
            return;
        }
        match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => renderer.resize(size.width, size.height),
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                self.logic.advance((now - self.last_frame).as_secs_f32());
                self.last_frame = now;
                self.next_frame = now + Duration::from_millis(33);
                if let Err(error) = renderer.render(&self.logic) {
                    self.failure = Some(error.context("drawing scene"));
                    event_loop.exit();
                }
                let second = self.logic.time as u32;
                if second != self.last_title {
                    self.last_title = second;
                    let clock = if self.logic.real_time {
                        format!(" · {}", self.logic.clock_label())
                    } else {
                        String::new()
                    };
                    let calendar = if self.logic.automatic {
                        " · auto calendar"
                    } else {
                        ""
                    };
                    renderer.window.set_title(&format!(
                        "Smoke with Me · GLB / Rust · character {} · {} · {} · {} · season {} · outfit {} · look {} · camera {}%{}{} · sleep {:?}",
                        self.logic.character + 1,
                        if self.logic.greeting() {
                            "Hello"
                        } else {
                            "Idle"
                        },
                        if self.logic.night { "night" } else if self.logic.day { "day" } else { "dusk" },
                        self.logic.weather.label(),
                        ["spring", "summer", "autumn", "winter"][self.logic.season as usize],
                        ["casual", "winter", "summer"][self.logic.outfit()],
                        self.logic.look_label(),
                        self.logic.camera_zoom,
                        clock,
                        calendar,
                        self.logic.sleep_mode,
                    ));
                }
                return;
            }
            _ => {}
        }
        let was_paused = self.logic.paused;
        let before = self.logic.saved_settings();
        let exit = self.logic.event(
            &event,
            renderer.window.inner_size().width as f32,
            renderer.window.inner_size().height as f32,
            |cursor| renderer.pick(cursor),
        );
        if was_paused && !self.logic.paused {
            self.last_frame = Instant::now();
            self.next_frame = self.last_frame;
        }
        if self.logic.paused
            && matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Resized(_)
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::CursorLeft { .. }
                    | WindowEvent::Focused(_)
            )
        {
            renderer.window.request_redraw();
        }
        let after = self.logic.saved_settings();
        if before != after {
            self.last_title = u32::MAX;
            if let Some(settings) = &self.settings {
                if let Err(error) = settings.save(after) {
                    eprintln!("Save settings: {error:#}");
                }
            }
        }
        if exit {
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(renderer) = &self.renderer {
            if self.logic.paused {
                event_loop.set_control_flow(ControlFlow::Wait);
                return;
            }
            if Instant::now() >= self.next_frame {
                renderer.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        }
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let check = args.peek().is_some_and(|s| s == "--check-assets");
    if check {
        args.next();
    }
    let phone = !check && args.peek().is_some_and(|s| s == "--phone");
    if phone {
        args.next();
    }
    let snapshot = if !check && args.peek().is_some_and(|s| s == "--snapshot") {
        args.next();
        let usage = "expected --snapshot FILE.png WIDTH HEIGHT SECONDS [ROOT]";
        let mut next = || args.next().ok_or_else(|| anyhow::anyhow!(usage));
        Some((
            PathBuf::from(next()?),
            next()?.to_string_lossy().parse::<u32>()?,
            next()?.to_string_lossy().parse::<u32>()?,
            next()?.to_string_lossy().parse::<f32>()?,
        ))
    } else {
        None
    };
    let root = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
    anyhow::ensure!(args.next().is_none(), "unexpected extra arguments");
    if check {
        return assets::check(&root);
    }
    let settings = SettingsStore::discover();
    let mut logic = Logic::default();
    if let Some(store) = &settings {
        logic.apply_settings(store.load(logic.saved_settings()));
    }
    logic.phone_open = phone;
    logic.advance(0.0);
    if let Some((path, width, height, seconds)) = snapshot {
        return pollster::block_on(renderer::snapshot(
            &root, &path, width, height, seconds, logic,
        ));
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        failure: None,
        root,
        renderer: None,
        logic,
        settings,
        last_frame: Instant::now(),
        next_frame: Instant::now(),
        last_title: u32::MAX,
    };
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.failure {
        return Err(error);
    }
    Ok(())
}
