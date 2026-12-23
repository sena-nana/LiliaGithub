//! 从 workflow 定义整理出任务依赖图(纯函数)。

use lilia_github_contracts::workspace::GitHubWorkflowJob;
use serde_yaml_ng::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct Node {
    pub key: String,
    pub name: String,
    /// 这个定义展开出的实际任务,矩阵任务会有多个。
    pub jobs: Vec<u64>,
    pub needs: Vec<String>,
}

/// 任务之间没有依赖,或者定义读不出来时返回空:此时任务列表已经说明一切。
pub fn graph(definition: &str, jobs: &[GitHubWorkflowJob]) -> Vec<Node> {
    let Ok(workflow) = serde_yaml_ng::from_str::<Value>(definition) else {
        return Vec::new();
    };
    let Some(definitions) = workflow.get("jobs").and_then(Value::as_mapping) else {
        return Vec::new();
    };
    let nodes: Vec<Node> = definitions
        .iter()
        .filter_map(|(key, job)| {
            let key = key.as_str()?;
            let name = job.get("name").and_then(Value::as_str);
            Some(Node {
                key: key.to_owned(),
                name: name
                    .filter(|name| !name.contains("${{"))
                    .unwrap_or(key)
                    .to_owned(),
                jobs: jobs
                    .iter()
                    .filter(|job| belongs(&job.name, name.unwrap_or(key)))
                    .map(|job| job.id)
                    .collect(),
                needs: needs(job.get("needs")),
            })
        })
        .collect();
    let linked = nodes.iter().any(|node| {
        node.needs
            .iter()
            .any(|need| nodes.iter().any(|other| other.key == *need))
    });
    if linked { nodes } else { Vec::new() }
}

/// 矩阵任务显示为「名称 (参数)」,调用可复用 workflow 的显示为「名称 / 任务」。
fn belongs(job: &str, name: &str) -> bool {
    if let Some((prefix, _)) = name.split_once("${{") {
        return !prefix.trim().is_empty() && job.starts_with(prefix);
    }
    job.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(" (") || rest.starts_with(" / "))
}

fn needs(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(need)) => vec![need.clone()],
        Some(Value::Sequence(needs)) => needs
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: u64, name: &str) -> GitHubWorkflowJob {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "status": "completed", "conclusion": "success",
            "htmlUrl": "", "steps": []
        }))
        .unwrap()
    }

    #[test]
    fn matrix_and_reusable_jobs_collapse_into_their_definition() {
        let definition = "
jobs:
  test:
    strategy: { matrix: { os: [a, b] } }
  lint: { name: 检查 }
  release: { needs: [test, lint] }
";
        let jobs = [
            job(1, "test (a)"),
            job(2, "test (b)"),
            job(3, "检查 / fmt"),
            job(4, "release"),
            job(5, "testing"),
        ];
        let nodes = graph(definition, &jobs);
        let ids: Vec<_> = nodes.iter().map(|node| node.jobs.clone()).collect();
        assert_eq!(ids, [vec![1, 2], vec![3], vec![4]]);
        assert_eq!(nodes[2].needs, ["test", "lint"]);
    }

    #[test]
    fn independent_jobs_have_no_graph() {
        assert!(graph("jobs: { a: {}, b: {} }", &[job(1, "a")]).is_empty());
        assert!(graph(": 不是 yaml [", &[]).is_empty());
    }
}
