//! 工作区后端需要的宿主能力:设置文件、系统打开方式、事件上报。
//!
//! 设置文件沿用原应用的目录与格式(`<数据目录>/com.liliagithub.desktop/<文件>`,
//! 一个 JSON 对象),升级后无需重新登录或重新添加仓库。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::{fs, io};

use lilia_github_workspace::runtime::{StoreError, StoreErrorKind, WorkspaceRuntime};
use serde_json::{Map, Value};
use tokio::sync::mpsc::UnboundedSender;

const APP_DIRECTORY: &str = "com.liliagithub.desktop";

#[derive(Clone, Debug)]
pub struct HostEvent {
    pub name: String,
    pub payload: Value,
}

pub struct DesktopHost {
    directory: PathBuf,
    files: Mutex<HashMap<String, Map<String, Value>>>,
    events: UnboundedSender<HostEvent>,
}

impl DesktopHost {
    pub fn new(directory: PathBuf, events: UnboundedSender<HostEvent>) -> Self {
        Self {
            directory,
            files: Mutex::new(HashMap::new()),
            events,
        }
    }

    fn with_file<R>(
        &self,
        file: &str,
        f: impl FnOnce(&mut Map<String, Value>) -> R,
    ) -> Result<R, StoreError> {
        let mut files = self
            .files
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !files.contains_key(file) {
            files.insert(file.to_owned(), self.read(file)?);
        }
        Ok(f(files.entry(file.to_owned()).or_default()))
    }

    fn read(&self, file: &str) -> Result<Map<String, Value>, StoreError> {
        let bytes = match fs::read(self.directory.join(file)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
            Err(error) => return Err(StoreError::from_io(error)),
        };
        serde_json::from_slice(&bytes)
            .map_err(|error| StoreError::new(StoreErrorKind::Corrupt, error.to_string()))
    }
}

impl WorkspaceRuntime for DesktopHost {
    fn store_get(&self, file: &str, key: &str) -> Result<Option<Value>, StoreError> {
        self.with_file(file, |values| values.get(key).cloned())
    }

    fn store_set(&self, file: &str, key: &str, value: Value) -> Result<(), StoreError> {
        self.with_file(file, |values| {
            values.insert(key.to_owned(), value);
        })
    }

    fn store_delete(&self, file: &str, key: &str) -> Result<(), StoreError> {
        self.with_file(file, |values| {
            values.remove(key);
        })
    }

    /// 先写临时文件再改名,中途退出不会留下半份设置。
    fn store_save(&self, file: &str) -> Result<(), StoreError> {
        self.with_file(file, |values| -> io::Result<()> {
            fs::create_dir_all(&self.directory)?;
            let target = self.directory.join(file);
            let temporary = self.directory.join(format!("{file}.tmp"));
            fs::write(&temporary, serde_json::to_vec_pretty(values)?)?;
            fs::rename(temporary, target)
        })?
        .map_err(StoreError::from_io)
    }

    // 文件对话框属于窗口,由界面层打开后把路径交给后端,后端不会反过来请求。
    fn pick_folder(&self, _title: Option<&str>) -> Result<Option<String>, String> {
        Err("文件夹选择由窗口处理".to_owned())
    }

    fn pick_files(&self, _title: Option<&str>) -> Result<Option<Vec<String>>, String> {
        Err("文件选择由窗口处理".to_owned())
    }

    fn open_path(&self, path: &str, with: Option<&str>) -> Result<(), String> {
        open_external(path, with)
    }

    fn open_url(&self, url: &str, with: Option<&str>) -> Result<(), String> {
        open_external(url, with)
    }

    fn data_dir(&self) -> Option<PathBuf> {
        Some(self.directory.clone())
    }

    fn emit(&self, event: &str, payload: Value) -> Result<(), String> {
        self.events
            .send(HostEvent {
                name: event.to_owned(),
                payload,
            })
            .map_err(|error| error.to_string())
    }
}

fn open_external(target: &str, with: Option<&str>) -> Result<(), String> {
    match with {
        Some(program) => open::with_detached(target, program),
        None => open::that_detached(target),
    }
    .map_err(|error| error.to_string())
}

/// 系统的应用数据目录;`LILIA_GITHUB_DATA_DIR` 可指向另一份数据,便于并行运行与验证。
pub fn data_directory() -> Option<PathBuf> {
    if let Some(directory) = std::env::var_os("LILIA_GITHUB_DATA_DIR") {
        return Some(PathBuf::from(directory));
    }
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "windows") {
        variable("APPDATA")
    } else if cfg!(target_os = "macos") {
        variable("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        variable("XDG_DATA_HOME").or_else(|| variable("HOME").map(|home| home.join(".local/share")))
    };
    Some(base?.join(APP_DIRECTORY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn host(directory: &std::path::Path) -> DesktopHost {
        let (events, _) = tokio::sync::mpsc::unbounded_channel();
        DesktopHost::new(directory.to_path_buf(), events)
    }

    #[test]
    fn saved_settings_are_read_back_by_a_new_process() {
        let directory = std::env::temp_dir().join(format!("lilia-host-{}", std::process::id()));
        let first = host(&directory);
        first.store_set("a.json", "root", json!("/code")).unwrap();
        first.store_set("a.json", "gone", json!(1)).unwrap();
        first.store_delete("a.json", "gone").unwrap();
        first.store_save("a.json").unwrap();

        let second = host(&directory);
        assert_eq!(
            second.store_get("a.json", "root").unwrap(),
            Some(json!("/code"))
        );
        assert_eq!(second.store_get("a.json", "gone").unwrap(), None);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_damaged_settings_file_is_reported_and_kept() {
        let directory = std::env::temp_dir().join(format!("lilia-bad-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("a.json"), "{ 半份").unwrap();
        let host = host(&directory);
        let error = host.store_get("a.json", "root").unwrap_err();
        assert_eq!(error.kind(), StoreErrorKind::Corrupt);
        assert!(host.store_save("a.json").is_err());
        assert_eq!(
            fs::read_to_string(directory.join("a.json")).unwrap(),
            "{ 半份"
        );
        fs::remove_dir_all(directory).unwrap();
    }
}
