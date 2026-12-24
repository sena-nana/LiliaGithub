//! 手动运行 workflow。

use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;

use lilia_github_contracts::workspace::{GitHubBranchWorkflows, GitHubWorkflowDefinition};
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::github::{
    build_client, clear_github_project_repo_cache, github_headers, github_json,
    github_repo_api_url, github_require_scope, github_require_token, github_send,
    GITHUB_REPO_SCOPE,
};
use crate::workspace::operations::OperationKind;
use crate::workspace::run_core_operation;

const DIRECTORY: &str = ".github/workflows";
const READ_FAILURE: &str = "读取 workflow 失败";
const RUN_FAILURE: &str = "运行 workflow 失败";
/// 新的运行要过一小会儿才能读到。
const APPEAR_ATTEMPTS: usize = 10;
const APPEAR_INTERVAL: Duration = Duration::from_millis(500);

const QUERY: &str = r#"query BranchWorkflows($owner: String!, $name: String!, $path: String!) {
  repository(owner: $owner, name: $name) {
    defaultBranchRef { name }
    object(expression: $path) { ... on Tree { entries {
      name object { ... on Blob { text } }
    } } }
  }
}"#;

#[derive(Deserialize)]
struct Registered {
    workflows: Vec<Workflow>,
}

#[derive(Deserialize)]
struct Workflow {
    id: u64,
    path: String,
    state: String,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<ResponseError>,
}

#[derive(Deserialize)]
struct ResponseError {
    message: String,
}

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    default_branch_ref: Option<Branch>,
    object: Option<Tree>,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
}

#[derive(Deserialize)]
struct Tree {
    #[serde(default)]
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    object: Option<Blob>,
}

#[derive(Deserialize)]
struct Blob {
    text: Option<String>,
}

/// `branch` 上启用着的 workflow;为空时读取默认分支。
pub async fn github_list_branch_workflows(
    app: AppHandle,
    repo_full_name: String,
    branch: Option<String>,
) -> Result<GitHubBranchWorkflows, String> {
    run_core_operation(
        app.clone(),
        OperationKind::GitHubRead,
        "读取 workflow",
        move || {
            let (_binding, token) = github_require_token(&app)?;
            let client = build_client(&app)?;
            let url = github_repo_api_url(&repo_full_name)?;
            let registered: Registered = github_json(
                READ_FAILURE,
                github_send(
                    &app,
                    READ_FAILURE,
                    github_headers(
                        client
                            .get(format!("{url}/actions/workflows"))
                            .query(&[("per_page", "100")]),
                        Some(&token),
                    ),
                )?,
            )?;
            let (owner, name) = repo_full_name.split_once('/').unwrap_or_default();
            let source = branch.as_deref().unwrap_or("HEAD");
            let body = json!({ "query": QUERY, "variables": {
                "owner": owner, "name": name, "path": format!("{source}:{DIRECTORY}"),
            } });
            let response: Response = github_json(
                READ_FAILURE,
                github_send(
                    &app,
                    READ_FAILURE,
                    github_headers(
                        client.post("https://api.github.com/graphql").json(&body),
                        Some(&token),
                    ),
                )?,
            )?;
            branch_workflows(registered, response, branch)
        },
    )
    .await
}

/// GitHub 只能运行在默认分支上登记过、没有停用的 workflow,参数则以所选分支为准。
fn branch_workflows(
    registered: Registered,
    response: Response,
    branch: Option<String>,
) -> Result<GitHubBranchWorkflows, String> {
    let Some(repository) = response.data.and_then(|data| data.repository) else {
        let reason = response.errors.into_iter().next();
        return Err(reason.map_or_else(
            || READ_FAILURE.to_string(),
            |error| format!("{READ_FAILURE}：{}", error.message),
        ));
    };
    let branch = branch
        .or(repository.default_branch_ref.map(|branch| branch.name))
        .unwrap_or_default();
    let mut contents: BTreeMap<String, String> = repository
        .object
        .into_iter()
        .flat_map(|tree| tree.entries)
        .filter_map(|entry| Some((format!("{DIRECTORY}/{}", entry.name), entry.object?.text?)))
        .collect();
    let workflows = registered
        .workflows
        .into_iter()
        .filter(|workflow| workflow.state == "active")
        .filter_map(|workflow| {
            Some(GitHubWorkflowDefinition {
                id: workflow.id,
                content: contents.remove(&workflow.path)?,
                path: workflow.path,
                ref_name: branch.clone(),
            })
        })
        .collect();
    Ok(GitHubBranchWorkflows { branch, workflows })
}

/// 开始运行并返回它的编号。
pub async fn github_run_workflow(
    app: AppHandle,
    repo_full_name: String,
    workflow_id: u64,
    branch: String,
    inputs: BTreeMap<String, String>,
) -> Result<u64, String> {
    #[derive(Deserialize)]
    struct Started {
        workflow_run_id: u64,
    }
    run_core_operation(
        app.clone(),
        OperationKind::GitHubWrite,
        "运行 workflow",
        move || {
            let (binding, token) = github_require_token(&app)?;
            github_require_scope(&binding, GITHUB_REPO_SCOPE)?;
            let client = build_client(&app)?;
            let url = github_repo_api_url(&repo_full_name)?;
            let started: Started = github_json(
                RUN_FAILURE,
                github_send(
                    &app,
                    RUN_FAILURE,
                    github_headers(
                        client
                            .post(format!("{url}/actions/workflows/{workflow_id}/dispatches"))
                            .json(&json!({
                                "ref": branch, "inputs": inputs, "return_run_details": true,
                            })),
                        Some(&token),
                    ),
                )?,
            )?;
            clear_github_project_repo_cache(&app, &repo_full_name, &token)?;
            let run = format!("{url}/actions/runs/{}", started.workflow_run_id);
            for _ in 0..APPEAR_ATTEMPTS {
                // 运行已经开始,这里读不到只影响界面多快显示它。
                let request = github_headers(client.get(&run), Some(&token));
                match github_send(&app, RUN_FAILURE, request) {
                    Ok(response) if response.status() == StatusCode::NOT_FOUND => {
                        thread::sleep(APPEAR_INTERVAL);
                    }
                    _ => break,
                }
            }
            Ok(started.workflow_run_id)
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_workflows_present_on_the_branch_can_be_run() {
        let registered = serde_json::from_value(json!({ "workflows": [
            { "id": 1, "path": ".github/workflows/ci.yml", "state": "active" },
            { "id": 2, "path": ".github/workflows/off.yml", "state": "disabled_manually" },
            { "id": 3, "path": ".github/workflows/removed.yml", "state": "active" },
            { "id": 4, "path": "dynamic/pages/pages-build-deployment", "state": "active" },
        ] }))
        .unwrap();
        let response = serde_json::from_value(json!({ "data": { "repository": {
            "defaultBranchRef": { "name": "trunk" },
            "object": { "entries": [
                { "name": "ci.yml", "object": { "text": "name: CI" } },
                { "name": "off.yml", "object": { "text": "name: Off" } },
                { "name": "scripts", "object": {} },
            ] },
        } } }))
        .unwrap();
        let found = branch_workflows(registered, response, None).unwrap();
        assert_eq!(found.branch, "trunk");
        assert_eq!(
            found.workflows.iter().map(|it| it.id).collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(found.workflows[0].content, "name: CI");
    }
}
