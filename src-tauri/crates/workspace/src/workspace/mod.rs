pub mod amend;
mod app_delivery_handoff;
pub mod bulk;
pub mod checkouts;
pub mod code_review;
pub mod conversations;
pub mod file_browser;
pub mod github;
pub mod github_discussions;
pub mod home_attention;
pub mod hunks;
pub mod inbox;
pub mod launch;
pub mod launch_tray;
mod lilia_code_handoff;
pub(crate) mod operations;
mod path_relocation;
pub(crate) mod readme;
pub mod refresh;
pub(crate) mod repo_guard;
pub mod repos;
pub mod search;
pub mod settings;
mod shared;
pub mod storage;
pub mod system;
pub mod tasks;
pub(crate) mod watcher;
pub mod workflow_dispatch;

use crate::runtime::WorkspaceContext as AppHandle;
use operations::{run_operation, OperationKind, OperationSpec, VisibleOperation};

async fn run_core_operation<T, F>(
    app: AppHandle,
    kind: OperationKind,
    label: &'static str,
    task: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    run_core_operation_as(app, kind, None, label, task).await
}

async fn run_core_operation_as<T, F>(
    app: AppHandle,
    kind: OperationKind,
    visible_kind: Option<&'static str>,
    label: &'static str,
    task: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let mut spec = OperationSpec::new(kind);
    spec = match kind {
        OperationKind::LocalWrite => spec.priority(100),
        OperationKind::GitHubWrite => spec.priority(50),
        OperationKind::GitHubTransfer => spec.priority(25),
        OperationKind::WorkspaceAnalysis => spec.priority(-50),
        _ => spec,
    };
    if visible_kind == Some("repoStatus") {
        spec = spec.priority(50);
    }
    let task_kind = visible_kind.or(match kind {
        OperationKind::LocalWrite => Some("git"),
        OperationKind::GitHubWrite | OperationKind::GitHubTransfer => Some("github"),
        OperationKind::WorkspaceAnalysis => Some("workspace"),
        OperationKind::Bulk => Some("sync"),
        OperationKind::LaunchControl => Some("launch"),
        OperationKind::LocalRead | OperationKind::GitHubRead => None,
    });
    if let Some(task_kind) = task_kind {
        let priority = if visible_kind == Some("repoStatus") {
            "high"
        } else {
            match kind {
                OperationKind::LocalWrite | OperationKind::LaunchControl => "high",
                OperationKind::WorkspaceAnalysis => "low",
                _ => "normal",
            }
        };
        spec = spec.visible(VisibleOperation::new(task_kind, label).priority(priority));
    }
    run_operation(app, spec, task).await
}

#[cfg(test)]
mod tests;
