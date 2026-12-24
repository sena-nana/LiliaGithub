//! 审查时标为已看的文件。记的是文件内容的编号,内容变了标记就不再有效。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::shared::now_millis;

const STORE: &str = "lilia-github-review.json";
const KEY: &str = "seen";
const PULL_LIMIT: usize = 200;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeenFiles {
    changed_at: i64,
    /// 路径对应的内容编号。
    files: HashMap<String, String>,
}

fn load(app: &AppHandle) -> Result<HashMap<String, SeenFiles>, String> {
    // 读不懂的记录当作没有,只影响「已看」。
    Ok(app
        .store(STORE)?
        .get(KEY)?
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

fn pull_key(repo_full_name: &str, pull_number: u64) -> String {
    format!("{}#{pull_number}", repo_full_name.to_ascii_lowercase())
}

pub fn review_get_seen(
    app: AppHandle,
    repo_full_name: String,
    pull_number: u64,
) -> Result<HashMap<String, String>, String> {
    Ok(load(&app)?
        .remove(&pull_key(&repo_full_name, pull_number))
        .map(|seen| seen.files)
        .unwrap_or_default())
}

/// 保存一个 PR 的全部标记。
pub fn review_set_seen(
    app: AppHandle,
    repo_full_name: String,
    pull_number: u64,
    files: HashMap<String, String>,
) -> Result<(), String> {
    let mut all = load(&app)?;
    let key = pull_key(&repo_full_name, pull_number);
    if files.is_empty() {
        all.remove(&key);
    } else {
        let changed_at = now_millis();
        all.insert(key, SeenFiles { changed_at, files });
    }
    while all.len() > PULL_LIMIT {
        let oldest = all
            .iter()
            .min_by_key(|(_, seen)| seen.changed_at)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            all.remove(&oldest);
        }
    }
    let store = app.store(STORE)?;
    store.set(
        KEY,
        serde_json::to_value(&all).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    Ok(())
}
