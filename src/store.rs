use crate::model::{slugify, utc_now_iso, Guide};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hw_mode: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

pub struct TuiLockGuard {
    path: PathBuf,
}

impl Drop for TuiLockGuard {
    fn drop(&mut self) {
        if let Ok(content) = fs::read_to_string(&self.path) {
            if content.trim() == std::process::id().to_string() {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

impl Store {
    pub fn from_env() -> io::Result<Self> {
        let root = if let Some(custom) = env::var_os("STEPWISE_DIR") {
            let p = PathBuf::from(custom);
            if !p.as_os_str().is_empty() {
                p
            } else {
                default_state_dir()?
            }
        } else {
            default_state_dir()?
        };
        Ok(Self { root })
    }

    #[cfg(test)]
    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn guides_dir(&self) -> PathBuf {
        self.root.join("guides")
    }

    fn current_path(&self) -> PathBuf {
        self.root.join("current")
    }

    fn lock_path(&self) -> PathBuf {
        self.root.join("tui.lock")
    }

    fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn load_config(&self) -> UiConfig {
        fs::read_to_string(self.config_path())
            .ok()
            .and_then(|s| serde_json::from_str::<UiConfig>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, cfg: &UiConfig) -> io::Result<()> {
        self.ensure_dirs()?;
        let json = serde_json::to_string_pretty(cfg)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write(&self.config_path(), json.as_bytes())
    }

    pub fn guide_path(&self, id: &str) -> PathBuf {
        let safe_id = sanitize_id(id);
        self.guides_dir().join(format!("{safe_id}.json"))
    }

    fn ensure_dirs(&self) -> io::Result<()> {
        fs::create_dir_all(self.guides_dir())
    }

    pub fn load_guide(&self, id: &str) -> io::Result<Guide> {
        let path = self.guide_path(id);
        let content = fs::read_to_string(&path)?;
        let mut guide: Guide = serde_json::from_str(&content)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        guide.normalize();
        Ok(guide)
    }

    pub fn save_guide(&self, guide: &mut Guide) -> io::Result<()> {
        self.ensure_dirs()?;
        guide.normalize();
        let path = self.guide_path(&guide.id);
        if path.exists() {
            guide.revision = guide.revision.saturating_add(1).max(1);
        } else if guide.revision == 0 {
            guide.revision = 1;
        }
        guide.updated_at = utc_now_iso();
        let json = serde_json::to_string_pretty(guide)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write(&path, json.as_bytes())
    }

    pub fn save_new_or_replace(&self, guide: &mut Guide) -> io::Result<()> {
        self.ensure_dirs()?;
        guide.normalize();
        let path = self.guide_path(&guide.id);
        let prev_rev = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Guide>(&s).ok())
            .map(|g| g.revision)
            .unwrap_or(0);
        guide.revision = prev_rev.saturating_add(1).max(1);
        guide.updated_at = utc_now_iso();
        let json = serde_json::to_string_pretty(guide)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write(&path, json.as_bytes())
    }

    pub fn set_current(&self, id: &str) -> io::Result<()> {
        self.ensure_dirs()?;
        let safe_id = sanitize_id(id);
        atomic_write(&self.current_path(), safe_id.as_bytes())
    }

    pub fn get_current_id(&self) -> Option<String> {
        let raw = fs::read_to_string(self.current_path()).ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    pub fn resolve_active_guide(
        &self,
        explicit_id: Option<&str>,
        cwd: Option<&str>,
    ) -> io::Result<Option<Guide>> {
        if let Some(id) = explicit_id {
            return match self.load_guide(id) {
                Ok(g) => Ok(Some(g)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            };
        }

        if let Some(cur_id) = self.get_current_id() {
            match self.load_guide(&cur_id) {
                Ok(g) => return Ok(Some(g)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }

        let guides = self.list_guides()?;
        if let Some(cwd_str) = cwd {
            if let Some(found) = guides
                .iter()
                .find(|g| g.cwd.as_deref() == Some(cwd_str))
                .cloned()
            {
                return Ok(Some(found));
            }
        }

        Ok(guides.into_iter().next())
    }

    pub fn list_guides(&self) -> io::Result<Vec<Guide>> {
        let dir = self.guides_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut guides = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(mut g) = serde_json::from_str::<Guide>(&content) {
                    g.normalize();
                    guides.push(g);
                }
            }
        }
        guides.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(guides)
    }

    pub fn delete_guide(&self, id: &str) -> io::Result<bool> {
        let path = self.guide_path(id);
        let removed = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        };
        if let Some(cur) = self.get_current_id() {
            if cur == sanitize_id(id) {
                let _ = fs::remove_file(self.current_path());
            }
        }
        Ok(removed)
    }

    pub fn clear_all(&self) -> io::Result<usize> {
        let mut count = 0usize;
        let dir = self.guides_dir();
        if dir.exists() {
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json")
                    && fs::remove_file(&path).is_ok()
                {
                    count += 1;
                }
            }
        }
        let _ = fs::remove_file(self.current_path());
        Ok(count)
    }

    pub fn file_stamp(&self, id: &str) -> Option<(u128, u64)> {
        let meta = fs::metadata(self.guide_path(id)).ok()?;
        let modified = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some((modified, meta.len()))
    }

    pub fn acquire_tui_lock(&self) -> io::Result<TuiLockGuard> {
        self.ensure_dirs()?;
        let path = self.lock_path();
        let pid = std::process::id().to_string();
        atomic_write(&path, pid.as_bytes())?;
        Ok(TuiLockGuard { path })
    }

    pub fn is_tui_running(&self) -> bool {
        let lock_path = self.lock_path();
        let Ok(content) = fs::read_to_string(&lock_path) else {
            return false;
        };
        let Ok(pid) = content.trim().parse::<u32>() else {
            let _ = fs::remove_file(&lock_path);
            return false;
        };
        if pid == 0 {
            let _ = fs::remove_file(&lock_path);
            return false;
        }
        if is_process_alive(pid) {
            true
        } else {
            let _ = fs::remove_file(&lock_path);
            false
        }
    }
}

fn default_state_dir() -> io::Result<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_STATE_HOME") {
        let p = PathBuf::from(xdg);
        if !p.as_os_str().is_empty() {
            return Ok(p.join("stepwise"));
        }
    }
    let home = env::var_os("HOME").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Neither STEPWISE_DIR, XDG_STATE_HOME, nor HOME is set",
        )
    })?;
    Ok(PathBuf::from(home).join(".local/state/stepwise"))
}

fn sanitize_id(id: &str) -> String {
    let s = slugify(id);
    if s.is_empty() {
        "guide".to_string()
    } else {
        s
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{pid}.{nanos}"));
    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp_path, path)
}

#[cfg(unix)]
fn is_process_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(not(unix))]
fn is_process_alive(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Step, StepStatus};

    fn temp_store(name: &str) -> Store {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "stepwise-test-{name}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        Store::with_root(dir)
    }

    #[test]
    fn roundtrip_save_load_and_resolution() {
        let store = temp_store("roundtrip");
        let mut guide = Guide {
            id: String::new(),
            title: "Deploy Service".to_string(),
            summary: Some("Quick checklist".to_string()),
            cwd: Some("/tmp/proj".to_string()),
            steps: vec![Step {
                id: String::new(),
                title: "Run build".to_string(),
                action: Some("Compile release binary".to_string()),
                status: StepStatus::Pending,
                ..Step::default()
            }],
            revision: 0,
            updated_at: String::new(),
            handoff: None,
            messages: Vec::new(),
        };

        store.save_new_or_replace(&mut guide).unwrap();
        assert_eq!(guide.id, "deploy-service");
        assert_eq!(guide.revision, 1);

        store.set_current(&guide.id).unwrap();
        assert_eq!(store.get_current_id().as_deref(), Some("deploy-service"));

        let loaded = store.resolve_active_guide(None, None).unwrap().unwrap();
        assert_eq!(loaded.title, "Deploy Service");
        assert_eq!(loaded.steps[0].id, "step-1");

        guide.steps[0].status = StepStatus::Done;
        store.save_guide(&mut guide).unwrap();
        assert_eq!(guide.revision, 2);

        let list = store.list_guides().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].revision, 2);

        assert!(store.delete_guide(&guide.id).unwrap());
        assert!(store.list_guides().unwrap().is_empty());

        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn stale_tui_lock_is_cleaned_up() {
        let store = temp_store("lock");
        store.ensure_dirs().unwrap();
        // Use an implausibly dead PID
        fs::write(store.lock_path(), b"9999999").unwrap();
        assert!(!store.is_tui_running());
        assert!(!store.lock_path().exists());

        let guard = store.acquire_tui_lock().unwrap();
        assert!(store.is_tui_running());
        drop(guard);
        assert!(!store.lock_path().exists());

        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn ui_config_legacy_and_hw_mode_roundtrip() {
        let store = temp_store("config");
        store.ensure_dirs().unwrap();

        // Legacy config without hw_mode deserializes cleanly
        fs::write(store.config_path(), br#"{"theme":"tokyo"}"#).unwrap();
        let legacy = store.load_config();
        assert_eq!(legacy.theme.as_deref(), Some("tokyo"));
        assert_eq!(legacy.hw_mode, None);

        // Save with hw_mode and reload
        let updated = UiConfig {
            theme: Some("chalk".to_string()),
            hw_mode: Some("coop".to_string()),
        };
        store.save_config(&updated).unwrap();
        let reloaded = store.load_config();
        assert_eq!(reloaded, updated);

        let _ = fs::remove_dir_all(store.root());
    }
}
