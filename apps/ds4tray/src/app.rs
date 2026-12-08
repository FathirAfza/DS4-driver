//! The tray: winit event loop, tray icon, menu, and the link to the manager.
//!
//! The UI thread never waits for I/O. The manager thread queues events and
//! pokes the loop through an `EventLoopProxy` (PLAN §3).

use std::path::PathBuf;
use std::process::Command;

use app_core::hide::HideState;
use app_core::{
    Command as ManagerCommand, Config, ControllerManager, Notice, Problem, Status, UiEvent,
};
use crossbeam_channel::Receiver;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use crate::{icons, notify, view};

/// Where to get the driver (shown in the notification; the app never connects to it).
const VIGEM_URL: &str = "github.com/nefarius/ViGEmBus/releases";

/// Messages into the event loop from other threads.
#[derive(Debug)]
pub enum UserEvent {
    /// The manager queued something.
    Wake,
    /// The user clicked a menu item.
    Menu(MenuEvent),
}

/// What `main` hands over after setup.
pub struct Startup {
    /// The running manager; dropped at exit, which tears everything down.
    pub manager: ControllerManager,
    /// Events from the manager.
    pub events: Receiver<UiEvent>,
    /// The config in use.
    pub config: Config,
    /// Where the config lives, when `%APPDATA%` is known.
    pub config_path: Option<PathBuf>,
    /// Where the logs live.
    pub log_dir: Option<PathBuf>,
    /// Set when the config file was unusable; shown once the tray is up.
    pub config_warning: Option<String>,
}

struct Ids {
    hide: MenuId,
    restore: MenuId,
    settings: MenuId,
    open_config: MenuId,
    reload_config: MenuId,
    open_logs: MenuId,
    quit: MenuId,
}

struct Tray {
    icon: TrayIcon,
    label: MenuItem,
    hide: CheckMenuItem,
    ids: Ids,
    shown: Option<view::IconKind>,
}

struct App {
    manager: Option<ControllerManager>,
    events: Receiver<UiEvent>,
    config: Config,
    config_path: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    config_warning: Option<String>,
    tray: Option<Tray>,
    status: Status,
}

/// Creates the event loop. The manager needs its proxy (to wake the loop)
/// before [`run`] starts, so creation is separate.
///
/// # Errors
///
/// Fails when the event loop cannot be created.
pub fn new_event_loop() -> anyhow::Result<EventLoop<UserEvent>> {
    Ok(EventLoop::<UserEvent>::with_user_event().build()?)
}

/// Runs the event loop until the user picks Exit.
///
/// # Errors
///
/// Fails when the event loop stops with an error.
pub fn run(event_loop: EventLoop<UserEvent>, startup: Startup) -> anyhow::Result<()> {
    event_loop.set_control_flow(ControlFlow::Wait);
    install_menu_handler(event_loop.create_proxy());
    let Startup {
        manager,
        events,
        config,
        config_path,
        log_dir,
        config_warning,
    } = startup;
    let mut app = App {
        manager: Some(manager),
        events,
        config,
        config_path,
        log_dir,
        config_warning,
        tray: None,
        status: Status::default(),
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// A waker for the manager that pokes this event loop.
pub fn waker(proxy: EventLoopProxy<UserEvent>) -> app_core::Waker {
    std::sync::Arc::new(move || {
        let _ = proxy.send_event(UserEvent::Wake);
    })
}

fn install_menu_handler(proxy: EventLoopProxy<UserEvent>) {
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));
}

impl App {
    fn build_tray(&self) -> anyhow::Result<Tray> {
        let label = MenuItem::new(view::menu_label(&self.status), false, None);
        let hide = CheckMenuItem::new(
            "Hide original DS4 (HidHide)",
            true,
            self.config.general.hide_physical,
            None,
        );
        let restore = MenuItem::new("Restore DS4", true, None);
        let settings = MenuItem::new("Settings…", true, None);
        let open_config = MenuItem::new("Open config", true, None);
        let reload_config = MenuItem::new("Reload config", true, None);
        let open_logs = MenuItem::new("Open log folder", true, None);
        let quit = MenuItem::new("Exit", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &label,
            &PredefinedMenuItem::separator(),
            &hide,
            &restore,
            &PredefinedMenuItem::separator(),
            &settings,
            &open_config,
            &reload_config,
            &open_logs,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let kind = view::IconKind::Idle;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(make_icon(kind)?)
            .with_tooltip(view::tooltip(&self.status))
            .build()?;
        let ids = Ids {
            hide: hide.id().clone(),
            restore: restore.id().clone(),
            settings: settings.id().clone(),
            open_config: open_config.id().clone(),
            reload_config: reload_config.id().clone(),
            open_logs: open_logs.id().clone(),
            quit: quit.id().clone(),
        };
        Ok(Tray {
            icon,
            label,
            hide,
            ids,
            shown: Some(kind),
        })
    }

    /// Brings the icon, tooltip and label in line with `self.status`.
    fn refresh_tray(&mut self) {
        let low = self.config.general.low_battery_percent;
        let kind = view::icon_kind(&self.status, low);
        let Some(tray) = self.tray.as_mut() else {
            return;
        };
        if tray.shown != Some(kind) {
            match make_icon(kind) {
                Ok(icon) => {
                    if let Err(err) = tray.icon.set_icon(Some(icon)) {
                        tracing::warn!("cannot change the tray icon: {err}");
                    }
                    tray.shown = Some(kind);
                }
                Err(err) => tracing::warn!("cannot build the tray icon: {err}"),
            }
        }
        if let Err(err) = tray.icon.set_tooltip(Some(view::tooltip(&self.status))) {
            tracing::warn!("cannot change the tooltip: {err}");
        }
        tray.label.set_text(view::menu_label(&self.status));
        tray.hide.set_checked(self.config.general.hide_physical);
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                UiEvent::Status(status) => self.status = status,
                UiEvent::Notice(Notice::BackendUnavailable(problem)) => notify_problem(&problem),
                UiEvent::Notice(Notice::Hide(state)) => notify_hide(&state),
            }
        }
        self.refresh_tray();
    }

    fn on_menu(&mut self, event_loop: &ActiveEventLoop, id: &MenuId) {
        let Some(tray) = self.tray.as_ref() else {
            return;
        };
        if *id == tray.ids.quit {
            event_loop.exit();
        } else if *id == tray.ids.hide {
            self.set_hide(!self.config.general.hide_physical);
        } else if *id == tray.ids.restore {
            self.set_hide(false);
        } else if *id == tray.ids.settings {
            open_settings();
        } else if *id == tray.ids.open_config {
            self.open_config();
        } else if *id == tray.ids.reload_config {
            self.reload_config();
        } else if *id == tray.ids.open_logs {
            match &self.log_dir {
                Some(dir) => open_with("explorer", dir),
                None => notify::toast(
                    "DS4Tray",
                    "There is no log folder (LOCALAPPDATA is not set).",
                ),
            }
        }
    }

    fn open_config(&self) {
        let Some(path) = &self.config_path else {
            notify::toast("DS4Tray", "There is no config file (APPDATA is not set).");
            return;
        };
        if !path.exists()
            && let Err(err) = self.config.save(path)
        {
            tracing::warn!("cannot create the config file: {err}");
        }
        open_with("notepad", path);
    }

    /// Switches hiding on or off, saves it, and tells the manager. Off makes
    /// every device DS4Tray hid visible again ("Restore DS4" does the same).
    fn set_hide(&mut self, on: bool) {
        self.config.general.hide_physical = on;
        if let Some(path) = &self.config_path
            && let Err(err) = self.config.save(path)
        {
            tracing::warn!("cannot save the config: {err}");
        }
        if let Some(manager) = &self.manager {
            manager.send(ManagerCommand::SetConfig(Box::new(self.config.clone())));
        }
        self.refresh_tray();
    }

    fn reload_config(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let loaded = Config::load_or_default(&path);
        if let Some(warning) = &loaded.warning {
            tracing::warn!("config reload: {warning}");
            notify::toast(
                "DS4Tray: config problem",
                &format!("Using the default settings. {}", view::first_line(warning)),
            );
        } else {
            tracing::info!("config reloaded");
        }
        self.config = loaded.config.clone();
        if let Some(manager) = &self.manager {
            manager.send(ManagerCommand::SetConfig(Box::new(loaded.config)));
        }
        self.refresh_tray();
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        // The tray icon must be created once the event loop is running
        // (tray-icon documentation).
        if cause != StartCause::Init || self.tray.is_some() {
            return;
        }
        match self.build_tray() {
            Ok(tray) => self.tray = Some(tray),
            Err(err) => {
                tracing::error!("cannot create the tray icon: {err}");
                event_loop.exit();
                return;
            }
        }
        if let Some(warning) = self.config_warning.take() {
            notify::toast(
                "DS4Tray: config problem",
                &format!("Using the default settings. {}", view::first_line(&warning)),
            );
        }
        self.drain_events();
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Wake => self.drain_events(),
            UserEvent::Menu(menu) => self.on_menu(event_loop, menu.id()),
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Dropping the manager stops the session: motors off, lightbar back,
        // virtual controller removed, thread joined (PLAN §3).
        tracing::info!("exiting");
        self.tray = None;
        self.manager = None;
    }
}

fn make_icon(kind: view::IconKind) -> anyhow::Result<Icon> {
    Ok(Icon::from_rgba(
        icons::render(kind),
        icons::SIZE,
        icons::SIZE,
    )?)
}

fn notify_problem(problem: &Problem) {
    match problem {
        Problem::DriverMissing => notify::toast(
            "DS4Tray: ViGEmBus is not installed",
            &format!(
                "DS4Tray needs ViGEmBus v1.22.0 to create the virtual Xbox 360 controller. Download: {VIGEM_URL}"
            ),
        ),
        other => notify::toast("DS4Tray: problem", &view::problem_text(other)),
    }
}

fn notify_hide(state: &HideState) {
    match state {
        HideState::NotInstalled => notify::toast(
            "DS4Tray: HidHide is not installed",
            "Games may see the DS4 and the virtual Xbox controller at the same time. Install HidHide v1.5.230, or untick Hide original DS4 in the tray menu.",
        ),
        HideState::TurnedOff => notify::toast(
            "DS4Tray: HidHide is switched off",
            "The DS4 stays visible to games. Turn on device hiding in HidHide Configuration Client; DS4Tray does not change that setting.",
        ),
        _ => {}
    }
}

/// Starts `program` on `path` and does not wait for it.
fn open_with(program: &str, path: &std::path::Path) {
    if let Err(err) = Command::new(program).arg(path).spawn() {
        tracing::warn!("cannot start {program}: {err}");
    }
}

/// Starts the settings window: a separate program next to this one (ADR-0003).
/// A second click while it is open does nothing; the window holds a mutex.
fn open_settings() {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("ds4tray-settings.exe")));
    match exe {
        Some(path) if path.exists() => {
            if let Err(err) = Command::new(&path).spawn() {
                tracing::warn!("cannot start the settings window: {err}");
            }
        }
        _ => notify::toast(
            "DS4Tray",
            "ds4tray-settings.exe was not found next to ds4tray.exe.",
        ),
    }
}
