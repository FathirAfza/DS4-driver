//! Hiding the physical controller with `HidHide` (FR-10, ADR-0005).
//!
//! Session blacklist first: the driver drops those entries itself when this
//! process ends, crash included. Drivers without it (v1.5.230 and older) get
//! the persistent blacklist, guarded by `hidden.toml`: IDs are written there
//! *before* they are hidden, and [`Hider::recover`] removes whatever is still
//! listed at the next start. Only our own entries are ever changed, and the
//! global `HidHide` switch is never touched.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use hidhide_client::Error as HidHideError;
use serde::{Deserialize, Serialize};

/// What the tray shows about hiding.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HideState {
    /// Hiding is switched off in the config.
    #[default]
    Disabled,
    /// On, but no controller has been hidden yet.
    Waiting,
    /// The controller is hidden from other programs.
    Hidden,
    /// `HidHide` is not installed.
    NotInstalled,
    /// `HidHide` is installed but its global switch is off; DS4Tray leaves it alone.
    TurnedOff,
    /// The last attempt failed (busy, or an error); it is retried.
    Failed(String),
}

/// The `HidHide` operations DS4Tray needs. Each call opens and closes the
/// control device (it accepts one client at a time). Tests use a fake.
pub trait HidHideApi: Send {
    /// The global switch.
    ///
    /// # Errors
    ///
    /// [`HidHideError::NotInstalled`], [`HidHideError::Busy`] or I/O.
    fn active(&mut self) -> Result<bool, HidHideError>;
    /// Adds `image` to the whitelist unless it is there; keeps other entries.
    ///
    /// # Errors
    ///
    /// As [`HidHideApi::active`].
    fn whitelist_add(&mut self, image: &str) -> Result<(), HidHideError>;
    /// Hides `ids` until this process ends.
    ///
    /// # Errors
    ///
    /// [`HidHideError::Unsupported`] on old drivers.
    fn session_add(&mut self, ids: &[String]) -> Result<(), HidHideError>;
    /// Drops this process's session entries.
    ///
    /// # Errors
    ///
    /// As [`HidHideApi::session_add`].
    fn session_clear(&mut self) -> Result<(), HidHideError>;
    /// The persistent blacklist as it is now.
    ///
    /// # Errors
    ///
    /// As [`HidHideApi::active`].
    fn blacklist(&mut self) -> Result<Vec<String>, HidHideError>;
    /// Adds `ids` to the persistent blacklist; keeps other entries.
    ///
    /// # Errors
    ///
    /// As [`HidHideApi::active`].
    fn blacklist_add(&mut self, ids: &[String]) -> Result<(), HidHideError>;
    /// Removes `ids` from the persistent blacklist; keeps other entries.
    ///
    /// # Errors
    ///
    /// As [`HidHideApi::active`].
    fn blacklist_remove(&mut self, ids: &[String]) -> Result<(), HidHideError>;
}

/// The real driver (Windows).
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct Driver;

#[cfg(windows)]
impl HidHideApi for Driver {
    fn active(&mut self) -> Result<bool, HidHideError> {
        hidhide_client::Control::open()?.active()
    }

    fn whitelist_add(&mut self, image: &str) -> Result<(), HidHideError> {
        let control = hidhide_client::Control::open()?;
        let list = control.whitelist()?;
        if let Some(new) = hidhide_client::contract::with_entries(&list, &[image.to_owned()]) {
            control.set_whitelist(&new)?;
        }
        Ok(())
    }

    fn session_add(&mut self, ids: &[String]) -> Result<(), HidHideError> {
        hidhide_client::Control::open()?.add_session(ids)
    }

    fn session_clear(&mut self) -> Result<(), HidHideError> {
        hidhide_client::Control::open()?.clear_session()
    }

    fn blacklist(&mut self) -> Result<Vec<String>, HidHideError> {
        hidhide_client::Control::open()?.blacklist()
    }

    fn blacklist_add(&mut self, ids: &[String]) -> Result<(), HidHideError> {
        let control = hidhide_client::Control::open()?;
        let list = control.blacklist()?;
        if let Some(new) = hidhide_client::contract::with_entries(&list, ids) {
            control.set_blacklist(&new)?;
        }
        Ok(())
    }

    fn blacklist_remove(&mut self, ids: &[String]) -> Result<(), HidHideError> {
        let control = hidhide_client::Control::open()?;
        let list = control.blacklist()?;
        if let Some(new) = hidhide_client::contract::without_entries(&list, ids) {
            control.set_blacklist(&new)?;
        }
        Ok(())
    }
}

/// This program's path in the NT form `HidHide`'s whitelist uses, or `None`
/// when Windows cannot tell (hiding then reports a failure instead of hiding
/// the controller from DS4Tray itself).
#[cfg(windows)]
#[must_use]
pub fn own_image_path() -> Option<String> {
    hidhide_client::own_image_path()
        .inspect_err(|err| tracing::warn!("cannot resolve DS4Tray's own path for HidHide: {err}"))
        .ok()
}

/// `hidden.toml`: device IDs DS4Tray put on the persistent blacklist.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Journal {
    hidden: Vec<String>,
}

/// `%LOCALAPPDATA%\DS4Tray\hidden.toml`, or `None` when `%LOCALAPPDATA%` is not set.
#[must_use]
pub fn journal_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join("DS4Tray").join("hidden.toml"))
}

fn read_journal(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str::<Journal>(&text).ok())
        .map(|j| j.hidden)
        .unwrap_or_default()
}

fn write_journal(path: &Path, ids: &[String]) -> io::Result<()> {
    if ids.is_empty() {
        return match fs::remove_file(path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    let text = toml::to_string(&Journal {
        hidden: ids.to_vec(),
    })
    .map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

/// Unhides everything `hidden.toml` lists. For the panic hook and the start of
/// the app; returns how many IDs were released.
///
/// # Errors
///
/// When `HidHide` refuses (the journal is then kept for the next try).
pub fn restore_from_journal(
    api: &mut dyn HidHideApi,
    journal: &Path,
) -> Result<usize, HidHideError> {
    let ids = read_journal(journal);
    if ids.is_empty() {
        return Ok(0);
    }
    match api.blacklist_remove(&ids) {
        // Nothing to undo when HidHide is gone.
        Ok(()) | Err(HidHideError::NotInstalled) => {}
        Err(err) => return Err(err),
    }
    write_journal(journal, &[]).map_err(HidHideError::Io)?;
    Ok(ids.len())
}

/// Which list hides our devices on this driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Session,
    Persistent,
}

/// Hides and unhides the physical controller. Lives on the manager thread.
pub struct Hider {
    api: Box<dyn HidHideApi>,
    journal: Option<PathBuf>,
    image: Option<String>,
    whitelisted: bool,
    mode: Option<Mode>,
    /// IDs waiting to be hidden (retried while `HidHide` is busy or off).
    pending: Vec<String>,
    /// IDs this run put on the persistent blacklist (only those: entries the
    /// user had already made are never removed by DS4Tray).
    persistent: Vec<String>,
    /// IDs this run put on the session blacklist (the driver does not de-duplicate).
    session_ids: Vec<String>,
    session_used: bool,
    state: HideState,
}

impl Hider {
    /// `image` is this program's NT path for the whitelist; `journal` is where
    /// persistent entries are recorded (`None`: the persistent fallback is off,
    /// because it could not be undone after a crash).
    #[must_use]
    pub fn new(api: Box<dyn HidHideApi>, journal: Option<PathBuf>, image: Option<String>) -> Self {
        Self {
            api,
            journal,
            image,
            whitelisted: false,
            mode: None,
            pending: Vec::new(),
            persistent: Vec::new(),
            session_ids: Vec::new(),
            session_used: false,
            state: HideState::Disabled,
        }
    }

    /// The current state.
    #[must_use]
    pub fn state(&self) -> &HideState {
        &self.state
    }

    /// Releases what an earlier run left hidden (kill, logoff, power loss).
    pub fn recover(&mut self) {
        let Some(journal) = self.journal.clone() else {
            return;
        };
        match restore_from_journal(self.api.as_mut(), &journal) {
            Ok(0) => {}
            Ok(n) => tracing::info!("released {n} device(s) a previous run left hidden"),
            Err(err) => {
                tracing::warn!("could not release devices a previous run left hidden: {err}");
            }
        }
    }

    /// Hiding is on: hide `instance_id` (now, or as soon as `HidHide` allows).
    pub fn hide(&mut self, instance_id: &str) {
        if !self.pending.iter().any(|p| p == instance_id) {
            self.pending.push(instance_id.to_owned());
        }
        if self.state == HideState::Disabled {
            self.state = HideState::Waiting;
        }
        self.try_pending();
    }

    /// Hiding is on but nothing is connected yet. Checks `HidHide` right away,
    /// so a missing or switched-off driver is reported at start.
    pub fn enable(&mut self) {
        if matches!(self.state, HideState::Disabled | HideState::Waiting) {
            let state = self.probe();
            self.set(state);
        }
    }

    /// Tries again what failed earlier, and notices `HidHide` being installed
    /// or switched on later. Call it now and then.
    pub fn retry(&mut self) {
        if !self.pending.is_empty() {
            self.try_pending();
        } else if matches!(
            self.state,
            HideState::NotInstalled | HideState::TurnedOff | HideState::Failed(_)
        ) {
            let state = self.probe();
            self.set(state);
        }
    }

    /// What `HidHide` allows right now, before anything is hidden.
    fn probe(&mut self) -> HideState {
        match self.api.active() {
            Ok(true) | Err(HidHideError::Busy) => HideState::Waiting,
            Ok(false) => HideState::TurnedOff,
            Err(HidHideError::NotInstalled) => HideState::NotInstalled,
            Err(err) => HideState::Failed(err.to_string()),
        }
    }

    fn try_pending(&mut self) {
        match self.api.active() {
            Ok(true) => {}
            Ok(false) => return self.set(HideState::TurnedOff),
            Err(HidHideError::NotInstalled) => return self.set(HideState::NotInstalled),
            Err(err) => return self.set(HideState::Failed(err.to_string())),
        }
        if !self.whitelisted {
            // Whitelist first: otherwise DS4Tray would hide the controller from itself.
            let Some(image) = self.image.clone() else {
                return self.set(HideState::Failed(
                    "cannot find DS4Tray's own path".to_owned(),
                ));
            };
            if let Err(err) = self.api.whitelist_add(&image) {
                return self.set(HideState::Failed(err.to_string()));
            }
            self.whitelisted = true;
        }
        let ids = self.pending.clone();
        if self.mode != Some(Mode::Persistent) {
            let new: Vec<String> = ids
                .iter()
                .filter(|id| !self.session_ids.contains(id))
                .cloned()
                .collect();
            let added = if new.is_empty() {
                Ok(())
            } else {
                self.api.session_add(&new)
            };
            match added {
                Ok(()) => {
                    self.mode = Some(Mode::Session);
                    self.session_used = true;
                    self.session_ids.extend(new);
                    self.pending.clear();
                    return self.set(HideState::Hidden);
                }
                Err(HidHideError::Unsupported) => {
                    tracing::info!("HidHide has no session blacklist; using the persistent one");
                    self.mode = Some(Mode::Persistent);
                }
                Err(err) => return self.set(HideState::Failed(err.to_string())),
            }
        }
        // Persistent: record first, so a crash can always be undone (ADR-0005).
        let Some(journal) = self.journal.clone() else {
            return self.set(HideState::Failed(
                "no place to record hidden devices (LOCALAPPDATA is not set)".to_owned(),
            ));
        };
        // IDs already on the list belong to the user (or another program):
        // they are hidden already, and DS4Tray must never remove them later.
        let present = match self.api.blacklist() {
            Ok(list) => list,
            Err(err) => return self.set(HideState::Failed(err.to_string())),
        };
        let ids: Vec<String> = ids
            .into_iter()
            .filter(|id| !present.iter().any(|p| p.eq_ignore_ascii_case(id)))
            .collect();
        if ids.is_empty() {
            self.pending.clear();
            return self.set(HideState::Hidden);
        }
        let mut recorded = read_journal(&journal);
        for id in &ids {
            if !recorded.contains(id) {
                recorded.push(id.clone());
            }
        }
        if let Err(err) = write_journal(&journal, &recorded) {
            return self.set(HideState::Failed(format!(
                "cannot record hidden devices: {err}"
            )));
        }
        match self.api.blacklist_add(&ids) {
            Ok(()) => {
                for id in ids {
                    if !self.persistent.contains(&id) {
                        self.persistent.push(id);
                    }
                }
                self.pending.clear();
                self.set(HideState::Hidden);
            }
            Err(err) => self.set(HideState::Failed(err.to_string())),
        }
    }

    /// Makes every device this run hid visible again (exit, or hiding switched
    /// off). Also releases anything `hidden.toml` still lists.
    ///
    /// # Errors
    ///
    /// A message when `HidHide` refused; the journal is kept so the next start retries.
    pub fn unhide_all(&mut self) -> Result<(), String> {
        self.pending.clear();
        let mut problem = None;
        if self.session_used {
            match self.api.session_clear() {
                Ok(()) | Err(HidHideError::NotInstalled) => {
                    self.session_used = false;
                    self.session_ids.clear();
                }
                // The driver also drops session entries when the process ends.
                Err(err) => problem = Some(err.to_string()),
            }
        }
        let mut ids = self.persistent.clone();
        if let Some(journal) = &self.journal {
            for id in read_journal(journal) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        if !ids.is_empty() {
            match self.api.blacklist_remove(&ids) {
                Ok(()) | Err(HidHideError::NotInstalled) => {
                    self.persistent.clear();
                    if let Some(journal) = &self.journal
                        && let Err(err) = write_journal(journal, &[])
                    {
                        problem = Some(format!("cannot clear the record of hidden devices: {err}"));
                    }
                }
                Err(err) => problem = Some(err.to_string()),
            }
        }
        self.state = HideState::Disabled;
        match problem {
            Some(p) => {
                tracing::warn!("could not unhide the controller: {p}");
                Err(p)
            }
            None => Ok(()),
        }
    }

    fn set(&mut self, state: HideState) {
        if self.state != state {
            match &state {
                HideState::Hidden => tracing::info!("controller hidden from other programs"),
                HideState::Failed(why) => tracing::warn!("cannot hide the controller: {why}"),
                other => tracing::info!("hiding: {other:?}"),
            }
        }
        self.state = state;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::*;

    /// A fake `HidHide` with lists the tests can look at.
    #[derive(Default)]
    #[allow(clippy::struct_excessive_bools)] // test double: one flag per driver behaviour
    struct World {
        installed: bool,
        active: bool,
        session_supported: bool,
        busy: bool,
        whitelist: Vec<String>,
        blacklist: Vec<String>,
        session: Vec<String>,
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<World>>);

    impl Fake {
        fn new(world: World) -> Self {
            Self(Arc::new(Mutex::new(world)))
        }

        fn with<R>(&self, f: impl FnOnce(&mut World) -> R) -> R {
            f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
        }

        fn gate(&self) -> Result<(), HidHideError> {
            self.with(|w| {
                if !w.installed {
                    Err(HidHideError::NotInstalled)
                } else if w.busy {
                    Err(HidHideError::Busy)
                } else {
                    Ok(())
                }
            })
        }
    }

    impl HidHideApi for Fake {
        fn active(&mut self) -> Result<bool, HidHideError> {
            self.gate()?;
            Ok(self.with(|w| w.active))
        }

        fn whitelist_add(&mut self, image: &str) -> Result<(), HidHideError> {
            self.gate()?;
            self.with(|w| {
                if !w.whitelist.iter().any(|e| e == image) {
                    w.whitelist.push(image.to_owned());
                }
            });
            Ok(())
        }

        fn session_add(&mut self, ids: &[String]) -> Result<(), HidHideError> {
            self.gate()?;
            self.with(|w| {
                if w.session_supported {
                    w.session.extend_from_slice(ids);
                    Ok(())
                } else {
                    Err(HidHideError::Unsupported)
                }
            })
        }

        fn session_clear(&mut self) -> Result<(), HidHideError> {
            self.gate()?;
            self.with(|w| w.session.clear());
            Ok(())
        }

        fn blacklist(&mut self) -> Result<Vec<String>, HidHideError> {
            self.gate()?;
            Ok(self.with(|w| w.blacklist.clone()))
        }

        fn blacklist_add(&mut self, ids: &[String]) -> Result<(), HidHideError> {
            self.gate()?;
            self.with(|w| {
                for id in ids {
                    if !w.blacklist.contains(id) {
                        w.blacklist.push(id.clone());
                    }
                }
            });
            Ok(())
        }

        fn blacklist_remove(&mut self, ids: &[String]) -> Result<(), HidHideError> {
            self.gate()?;
            self.with(|w| w.blacklist.retain(|e| !ids.contains(e)));
            Ok(())
        }
    }

    const IMAGE: &str = r"\Device\HarddiskVolume3\DS4Tray\ds4tray.exe";
    const PAD: &str = r"HID\VID_054C&PID_09CC\7&1&0000";

    fn journal(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ds4tray-hide-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("hidden.toml")
    }

    fn hider(fake: &Fake, journal: &Path) -> Hider {
        Hider::new(
            Box::new(fake.clone()),
            Some(journal.to_path_buf()),
            Some(IMAGE.to_owned()),
        )
    }

    fn installed(session_supported: bool) -> World {
        World {
            installed: true,
            active: true,
            session_supported,
            blacklist: vec!["someone-else".to_owned()],
            ..World::default()
        }
    }

    #[test]
    fn session_hiding_whitelists_first_and_leaves_no_record() {
        let fake = Fake::new(installed(true));
        let path = journal("session");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        assert_eq!(h.state(), &HideState::Hidden);
        fake.with(|w| {
            assert_eq!(w.whitelist, [IMAGE]);
            assert_eq!(w.session, [PAD]);
            assert_eq!(w.blacklist, ["someone-else"], "persistent list untouched");
        });
        assert!(!path.exists(), "nothing to recover with a session entry");
        h.unhide_all().unwrap();
        fake.with(|w| assert_eq!(w.session, Vec::<String>::new()));
    }

    #[test]
    fn old_drivers_get_the_persistent_list_with_a_record_first() {
        let fake = Fake::new(installed(false));
        let path = journal("persistent");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        assert_eq!(h.state(), &HideState::Hidden);
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else", PAD]));
        assert_eq!(read_journal(&path), [PAD]);

        h.unhide_all().unwrap();
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else"], "only our entry goes"));
        assert!(!path.exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_entry_the_user_made_is_never_removed() {
        // Common after DS4Windows: the DS4 is already ticked in HidHide.
        let fake = Fake::new(World {
            blacklist: vec!["someone-else".to_owned(), PAD.to_owned()],
            ..installed(false)
        });
        let path = journal("user-entry");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        assert_eq!(h.state(), &HideState::Hidden);
        assert!(!path.exists(), "nothing of ours to record");
        h.unhide_all().unwrap();
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else", PAD]));
        let mut next = hider(&fake, &path);
        next.recover();
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else", PAD]));
    }

    #[test]
    fn reconnecting_does_not_stack_session_entries() {
        let fake = Fake::new(installed(true));
        let path = journal("reconnect");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        h.hide(PAD);
        fake.with(|w| assert_eq!(w.session, [PAD]));
    }

    #[test]
    fn a_crashed_run_is_undone_at_the_next_start() {
        let fake = Fake::new(installed(false));
        let path = journal("crash");
        let mut first = hider(&fake, &path);
        first.hide(PAD);
        // The process dies here: no unhide_all.
        drop(first);
        fake.with(|w| assert!(w.blacklist.contains(&PAD.to_owned())));

        let mut second = hider(&fake, &path);
        second.recover();
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else"]));
        assert!(!path.exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_panic_hook_path_releases_the_record() {
        let fake = Fake::new(installed(false));
        let path = journal("panic");
        hider(&fake, &path).hide(PAD);
        let mut api = fake.clone();
        assert_eq!(restore_from_journal(&mut api, &path).unwrap(), 1);
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else"]));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_switched_off_hidhide_is_reported_and_left_alone() {
        let fake = Fake::new(World {
            active: false,
            ..installed(true)
        });
        let path = journal("off");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        assert_eq!(h.state(), &HideState::TurnedOff);
        fake.with(|w| {
            assert!(!w.active, "DS4Tray never switches HidHide on");
            assert_eq!(w.session, Vec::<String>::new());
        });
        // Once the user switches it on, the next retry hides the pad.
        fake.with(|w| w.active = true);
        h.retry();
        assert_eq!(h.state(), &HideState::Hidden);
    }

    #[test]
    fn a_missing_driver_is_reported_at_start_and_noticed_once_installed() {
        let fake = Fake::new(World::default());
        let path = journal("start");
        let mut h = hider(&fake, &path);
        h.enable();
        assert_eq!(h.state(), &HideState::NotInstalled);
        fake.with(|w| *w = installed(true));
        h.retry();
        assert_eq!(h.state(), &HideState::Waiting);
    }

    #[test]
    fn missing_or_busy_hidhide_is_retried() {
        let fake = Fake::new(World::default());
        let path = journal("missing");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        assert_eq!(h.state(), &HideState::NotInstalled);

        fake.with(|w| {
            *w = installed(true);
            w.busy = true;
        });
        h.retry();
        assert!(matches!(h.state(), HideState::Failed(_)));

        fake.with(|w| w.busy = false);
        h.retry();
        assert_eq!(h.state(), &HideState::Hidden);
    }

    #[test]
    fn without_a_record_file_the_persistent_list_is_not_touched() {
        let fake = Fake::new(installed(false));
        let mut h = Hider::new(Box::new(fake.clone()), None, Some(IMAGE.to_owned()));
        h.hide(PAD);
        assert!(matches!(h.state(), HideState::Failed(_)));
        fake.with(|w| assert_eq!(w.blacklist, ["someone-else"]));
    }

    #[test]
    fn a_refused_unhide_keeps_the_record_for_the_next_start() {
        let fake = Fake::new(installed(false));
        let path = journal("refused");
        let mut h = hider(&fake, &path);
        h.hide(PAD);
        fake.with(|w| w.busy = true);
        assert!(h.unhide_all().is_err());
        assert_eq!(read_journal(&path), [PAD]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
