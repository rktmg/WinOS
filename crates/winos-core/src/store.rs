//! Crash-safe persistence of [`State`].
use crate::model::State;
use crate::{IoContext, Result};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct Store {
    path: PathBuf,
}
pub enum Loaded {
    Fresh,
    Ok,
    /// The main file was unreadable; the previous version was used and the bad file kept.
    Recovered(PathBuf),
    Reset(PathBuf),
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    fn previous(&self) -> PathBuf {
        self.path.with_extension("json.bak")
    }
    fn read(p: &Path) -> Option<State> {
        let mut s: State = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
        s.normalize();
        Some(s)
    }
    pub fn load(&self) -> (State, Loaded) {
        if let Some(s) = Self::read(&self.path) {
            return (s, Loaded::Ok);
        }
        let damaged = self.path.exists().then(|| {
            let to = self.path.with_extension(format!("damaged-{}.json", crate::model::now()));
            let _ = std::fs::rename(&self.path, &to);
            to
        });
        match (Self::read(&self.previous()), damaged) {
            (Some(s), Some(d)) => (s, Loaded::Recovered(d)),
            (Some(s), None) => (s, Loaded::Ok),
            (None, Some(d)) => (State::default(), Loaded::Reset(d)),
            (None, None) => (State::default(), Loaded::Fresh),
        }
    }
    /// Writes a temporary file, syncs it, then swaps it in. The old file becomes the backup.
    pub fn save(&self, s: &State) -> Result<()> {
        let tmp = self.path.with_extension("json.new");
        let data = serde_json::to_vec_pretty(s).map_err(std::io::Error::other).ctx("Could not save settings")?;
        let mut f = std::fs::File::create(&tmp).ctx("Could not save settings")?;
        f.write_all(&data).and_then(|_| f.sync_all()).ctx("Could not save settings")?;
        if self.path.exists() {
            let _ = std::fs::rename(&self.path, self.previous());
        }
        std::fs::rename(&tmp, &self.path).ctx("Could not save settings")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winos-store-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn survives_a_torn_write() {
        let d = dir("torn");
        let st = Store::new(d.join("winos.json"));
        let mut s = State::default();
        s.settings.pointer_speed = 150;
        st.save(&s).unwrap();
        s.settings.pointer_speed = 200;
        st.save(&s).unwrap();
        std::fs::write(d.join("winos.json"), b"{\"schema\": 1, \"set").unwrap();
        let (s, how) = st.load();
        assert!(matches!(how, Loaded::Recovered(_)));
        assert_eq!(s.settings.pointer_speed, 150);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn starts_fresh_without_files() {
        let d = dir("fresh");
        assert!(matches!(Store::new(d.join("winos.json")).load().1, Loaded::Fresh));
        std::fs::remove_dir_all(d).unwrap();
    }
}
