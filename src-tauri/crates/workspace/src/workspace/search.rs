//! 跨仓库搜索:代码在本机用 `git grep` 查找,Issue 与 PR 由 GitHub 查找。

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;

use lilia_github_contracts::search::{
    CodeExcerpt, CodeSearch, CodeSearchFile, CodeSearchLine, IssueSearch, IssueSearchHit,
    IssueSearchState,
};
use serde_json::{json, Map, Value};

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::github::{
    build_client, github_headers, github_json, github_require_token, github_send,
};
use crate::workspace::inbox::visible_repos;
use crate::workspace::operations::OperationKind;
use crate::workspace::repos::{canonical_repo_path, git_command_lossy, safe_repo_file_path};
use crate::workspace::run_core_operation;
use crate::workspace::settings::repo_path_by_id;

const MAX_LINES: usize = 500;
const MAX_LINES_PER_REPO: usize = 200;
const MAX_LINES_PER_FILE: usize = 20;
/// 一行最多显示这么多字符,围绕匹配的位置截取。
const MAX_LINE_CHARS: usize = 240;
const WORKERS: usize = 4;
const EXCERPT_BEFORE: u32 = 8;
const EXCERPT_AFTER: u32 = 120;
const MAX_QUERY_CHARS: usize = 200;

const SEARCH_FAILURE: &str = "搜索失败";
/// 每次查询里的仓库数。GitHub 限制单条搜索语句的长度。
const REPOSITORIES_PER_SEARCH: usize = 20;
const HITS_PER_SEARCH: usize = 30;

static LATEST_SEARCH: AtomicU64 = AtomicU64::new(0);

struct Target {
    id: String,
    name: String,
    path: PathBuf,
}

// ---- 代码 ----

/// 在工作区的全部本地仓库里查找一段文字。全小写时不区分大小写。
pub async fn workspace_search_code(app: AppHandle, text: String) -> Result<CodeSearch, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalRead,
        "搜索代码",
        move || {
            let mut targets: Vec<Target> = visible_repos(&app)?
                .into_iter()
                .filter_map(|repo| {
                    Some(Target {
                        path: repo_path_by_id(&app, &repo.summary.id).ok()?,
                        id: repo.summary.id,
                        name: repo.summary.name,
                    })
                })
                .collect();
            targets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
            // 开始下一次搜索后,上一次不再继续。
            let own = LATEST_SEARCH.fetch_add(1, Ordering::Relaxed) + 1;
            Ok(search(targets, text.trim(), &|| {
                LATEST_SEARCH.load(Ordering::Relaxed) == own
            }))
        },
    )
    .await
}

fn search(targets: Vec<Target>, text: &str, wanted: &(dyn Fn() -> bool + Sync)) -> CodeSearch {
    if text.is_empty() {
        return CodeSearch::default();
    }
    let repositories = targets.len();
    let queue = Mutex::new(targets.into_iter().enumerate().collect::<VecDeque<_>>());
    let next = || {
        queue
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .pop_front()
    };
    let mut found: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    while let Some((order, target)) = next().filter(|_| wanted()) {
                        let result = search_repository(&target, text, wanted);
                        found.push((order, target.name, result));
                    }
                    found
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    });
    found.sort_by_key(|(order, ..)| *order);
    let mut result = CodeSearch {
        repositories,
        ..CodeSearch::default()
    };
    let mut lines = 0;
    for (_, name, found) in found {
        match found {
            Err(_) => result.failed.push(name),
            Ok((files, truncated)) => {
                result.truncated |= truncated;
                for file in files {
                    if lines >= MAX_LINES {
                        result.truncated = true;
                        break;
                    }
                    lines += file.lines.len();
                    result.files.push(file);
                }
            }
        }
    }
    result
}

fn search_repository(
    target: &Target,
    text: &str,
    wanted: &dyn Fn() -> bool,
) -> Result<(Vec<CodeSearchFile>, bool), String> {
    let mut args = vec![
        "grep",
        "-n",
        "-I",
        "-z",
        "--fixed-strings",
        "--no-color",
        "--no-column",
        "--full-name",
        "--untracked",
        // 与 --untracked 不能同时使用,用户可能在配置里打开了它。
        "--no-recurse-submodules",
    ];
    let ignore_case = !text.chars().any(char::is_uppercase);
    if ignore_case {
        args.push("--ignore-case");
    }
    args.extend(["-e", text]);
    let mut files: Vec<CodeSearchFile> = Vec::new();
    let (mut lines, mut truncated) = (0, false);
    let status = lilia_github_git::git_command_lines(&target.path, &args, |line| {
        let mut parts = line.splitn(3, |byte| *byte == 0);
        let (Some(path), Some(number), Some(content)) = (parts.next(), parts.next(), parts.next())
        else {
            return true;
        };
        let path = String::from_utf8_lossy(path);
        let Some(number) = std::str::from_utf8(number)
            .ok()
            .and_then(|number| number.parse().ok())
        else {
            return true;
        };
        if files.last().is_none_or(|file| file.path != path) {
            files.push(CodeSearchFile {
                repo_id: target.id.clone(),
                repo_name: target.name.clone(),
                path: path.into_owned(),
                lines: Vec::new(),
            });
        }
        let file = files.last_mut().expect("刚刚加入");
        if file.lines.len() == MAX_LINES_PER_FILE {
            truncated = true;
            return true;
        }
        file.lines.push(CodeSearchLine {
            number,
            text: around(&String::from_utf8_lossy(content), text),
        });
        lines += 1;
        truncated |= lines == MAX_LINES_PER_REPO;
        lines < MAX_LINES_PER_REPO && wanted()
    })
    .map_err(String::from)?;
    match status {
        // 1 表示没有匹配。
        None | Some(0 | 1) => Ok((files, truncated)),
        Some(_) => Err(SEARCH_FAILURE.to_string()),
    }
}

/// 去掉缩进;过长的行只留匹配附近的一段。
fn around(line: &str, text: &str) -> String {
    let line = line.trim();
    if line.chars().count() <= MAX_LINE_CHARS {
        return line.to_string();
    }
    let at = line
        .to_lowercase()
        .find(&text.to_lowercase())
        .and_then(|at| line.get(..at))
        .map_or(0, |before| before.chars().count());
    let start = at.saturating_sub(MAX_LINE_CHARS / 4);
    line.chars().skip(start).take(MAX_LINE_CHARS).collect()
}

/// 某一行附近的内容,用来预览搜索结果。
pub async fn repo_read_excerpt(
    app: AppHandle,
    repo_id: String,
    path: String,
    line: u32,
) -> Result<CodeExcerpt, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalRead,
        "读取文件",
        move || {
            let repo = repo_path_by_id(&app, &repo_id)?;
            Ok(CodeExcerpt {
                lines: excerpt(&repo, &path, line)?,
                branch: git_command_lossy(&repo, &["symbolic-ref", "--quiet", "--short", "HEAD"]),
            })
        },
    )
    .await
}

fn excerpt(repo: &Path, path: &str, line: u32) -> Result<Vec<CodeSearchLine>, String> {
    let file = safe_repo_file_path(repo, path)?;
    // 链接可能指向仓库外面。
    if !canonical_repo_path(&file).starts_with(canonical_repo_path(repo)) {
        return Err("文件路径必须位于仓库内".to_string());
    }
    let file = File::open(&file).map_err(|error| format!("无法读取文件：{error}"))?;
    let mut reader = BufReader::new(file);
    let first = line.saturating_sub(EXCERPT_BEFORE).max(1);
    let last = line.saturating_add(EXCERPT_AFTER);
    let mut lines = Vec::new();
    let mut buffer = Vec::new();
    for number in 1..=last {
        let read = if number < first {
            reader.skip_until(b'\n')
        } else {
            buffer.clear();
            lilia_github_git::read_line(&mut reader, &mut buffer, MAX_LINE_CHARS as u64 * 4)
        }
        .map_err(|error| format!("无法读取文件：{error}"))?;
        if read == 0 {
            break;
        }
        if number >= first {
            lines.push(CodeSearchLine {
                number,
                text: String::from_utf8_lossy(&buffer)
                    .trim_end()
                    .replace('\t', "    "),
            });
        }
    }
    Ok(lines)
}

// ---- Issue 与 PR ----

/// 在工作区仓库的 Issue 与 PR 里查找。标题里有这段文字的在前,其余按更新时间。
pub async fn workspace_search_issues(app: AppHandle, text: String) -> Result<IssueSearch, String> {
    run_core_operation(
        app.clone(),
        OperationKind::GitHubRead,
        "搜索 Issue 与 PR",
        move || {
            let names: BTreeSet<String> = visible_repos(&app)?
                .into_iter()
                .filter_map(|repo| repo.summary.github_full_name)
                .collect();
            let text: String = text.trim().chars().take(MAX_QUERY_CHARS).collect();
            if names.is_empty() || text.is_empty() {
                return Ok(IssueSearch::default());
            }
            let (_binding, token) = github_require_token(&app)?;
            let client = build_client(&app)?;
            let request = client
                .post("https://api.github.com/graphql")
                .json(&issues_request(
                    &names.into_iter().collect::<Vec<_>>(),
                    &text,
                ));
            let response = github_json(
                SEARCH_FAILURE,
                github_send(&app, SEARCH_FAILURE, github_headers(request, Some(&token)))?,
            )?;
            issue_hits(&response, &text)
        },
    )
    .await
}

fn issues_request(names: &[String], text: &str) -> Value {
    // 加上引号后,输入里的括号和 OR 只是要找的文字,不会改变搜索范围。
    let words: Vec<_> = text
        .split(|letter: char| letter.is_whitespace() || letter == '"')
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\""))
        .collect();
    let words = words.join(" ");
    let mut variables = Map::new();
    let mut parameters = Vec::new();
    let mut fields = String::new();
    for (index, names) in names.chunks(REPOSITORIES_PER_SEARCH).enumerate() {
        let scope: Vec<_> = names.iter().map(|name| format!("repo:{name}")).collect();
        // 高级搜索把空格当作「同时满足」,多个仓库必须写明是其中之一。
        let query = format!("{words} ({})", scope.join(" OR "));
        parameters.push(format!("$q{index}: String!"));
        fields.push_str(&format!(
            "s{index}: search(type: ISSUE_ADVANCED, first: {HITS_PER_SEARCH}, query: $q{index}) {{ nodes {{ ...Hit }} }}\n"
        ));
        variables.insert(format!("q{index}"), json!(query));
    }
    json!({
        "query": format!(
            "query WorkspaceIssueSearch({}) {{ {fields} }}
fragment Hit on SearchResultItem {{
  __typename
  ... on Issue {{ number title state updatedAt repository {{ nameWithOwner }} }}
  ... on PullRequest {{ number title pullState: state isDraft updatedAt repository {{ nameWithOwner }} }}
}}",
            parameters.join(", ")
        ),
        "variables": variables,
    })
}

fn issue_hits(response: &Value, text: &str) -> Result<IssueSearch, String> {
    let Some(data) = response["data"].as_object() else {
        return Err(match response["errors"][0]["message"].as_str() {
            Some(message) => format!("{SEARCH_FAILURE}：{message}"),
            None => SEARCH_FAILURE.to_string(),
        });
    };
    let mut hits: Vec<_> = data
        .values()
        .filter_map(|search| search["nodes"].as_array())
        .flatten()
        .filter_map(issue_hit)
        .collect();
    let text = text.to_lowercase();
    hits.sort_by_cached_key(|hit| {
        (
            !hit.title.to_lowercase().contains(&text),
            std::cmp::Reverse(hit.updated_at.clone()),
        )
    });
    Ok(IssueSearch {
        hits,
        incomplete: data.values().any(Value::is_null),
    })
}

fn issue_hit(node: &Value) -> Option<IssueSearchHit> {
    let pull_request = node["__typename"] == "PullRequest";
    let state = if pull_request {
        &node["pullState"]
    } else {
        &node["state"]
    };
    Some(IssueSearchHit {
        repo_full_name: node["repository"]["nameWithOwner"].as_str()?.to_string(),
        number: node["number"].as_u64()?,
        title: node["title"].as_str()?.to_string(),
        pull_request,
        state: match state.as_str()? {
            "MERGED" => IssueSearchState::Merged,
            "CLOSED" => IssueSearchState::Closed,
            _ if node["isDraft"] == true => IssueSearchState::Draft,
            _ => IssueSearchState::Open,
        },
        updated_at: node["updatedAt"].as_str().unwrap_or_default().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{init_git_repo, run_git, temp_dir};
    use std::fs;

    fn target(root: &Path, name: &str, files: &[(&str, &str)]) -> Target {
        let path = root.join(name);
        init_git_repo(&path);
        for (file, content) in files {
            let file = path.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        run_git(&path, &["add", "."]);
        Target {
            id: name.to_string(),
            name: name.to_string(),
            path,
        }
    }

    fn places(result: &CodeSearch) -> Vec<(String, String, Vec<u32>)> {
        result
            .files
            .iter()
            .map(|file| {
                (
                    file.repo_name.clone(),
                    file.path.clone(),
                    file.lines.iter().map(|line| line.number).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn code_is_found_in_every_repository_and_ignored_files_are_left_out() {
        let root = temp_dir("search-code");
        let first = target(
            &root,
            "aurora",
            &[
                ("src/同步 a.rs", "fn main() {}\n\tcall(a.b*);\n"),
                (".gitignore", "build\n"),
                ("build/out.rs", "call(a.b*)\n"),
            ],
        );
        fs::write(first.path.join("new.rs"), "CALL(A.B*)\ncall(axbb)\n").unwrap();
        run_git(
            &first.path,
            &["rm", "-q", "--cached", "-r", "--ignore-unmatch", "build"],
        );
        run_git(&first.path, &["config", "submodule.recurse", "true"]);
        let second = target(&root, "borealis", &[("b.rs", "call(a.b*)\n")]);
        let again = |target: &Target| Target {
            id: target.id.clone(),
            name: target.name.clone(),
            path: target.path.clone(),
        };

        let result = search(vec![again(&first), again(&second)], "call(a.b*", &|| true);
        assert_eq!(result.repositories, 2);
        assert!(result.failed.is_empty() && !result.truncated);
        let mut found = places(&result);
        found.sort();
        assert_eq!(
            found,
            [
                ("aurora".to_string(), "new.rs".to_string(), vec![1]),
                ("aurora".to_string(), "src/同步 a.rs".to_string(), vec![2]),
                ("borealis".to_string(), "b.rs".to_string(), vec![1]),
            ]
        );
        // 有大写字母时区分大小写。
        let result = search(vec![again(&first), again(&second)], "CALL", &|| true);
        assert_eq!(
            places(&result),
            [("aurora".to_string(), "new.rs".to_string(), vec![1])]
        );
        // 以减号开头的内容不是选项。
        assert!(search(vec![first], "--version", &|| true).failed.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_flood_of_matches_is_cut_and_a_broken_repository_does_not_hide_the_rest() {
        let root = temp_dir("search-flood");
        let long = format!("{}needle{}\n", "x".repeat(200_000), "y".repeat(200_000));
        let repo = target(
            &root,
            "aurora",
            &[
                ("a.txt", &"needle\n".repeat(5_000)),
                ("b.txt", &format!("短 needle\n{long}")),
            ],
        );
        let broken = Target {
            id: "gone".to_string(),
            name: "gone".to_string(),
            path: root.join("gone"),
        };
        let result = search(vec![broken, repo], "needle", &|| true);
        assert_eq!(result.failed, ["gone"]);
        assert!(result.truncated);
        assert_eq!(result.files[0].lines.len(), MAX_LINES_PER_FILE);
        assert_eq!(result.files[1].lines[0].text, "短 needle");
        for line in result.files.iter().flat_map(|file| &file.lines) {
            assert!(line.text.chars().count() <= MAX_LINE_CHARS);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_match_far_into_a_long_line_stays_visible() {
        let line = format!("{}Needle{}", "文".repeat(1_000), "字".repeat(1_000));
        let shown = around(&line, "needle");
        assert!(shown.contains("Needle"));
        assert_eq!(shown.chars().count(), MAX_LINE_CHARS);
    }

    #[test]
    fn an_excerpt_surrounds_the_line_and_never_leaves_the_repository() {
        let root = temp_dir("search-excerpt");
        let content: String = (1..=500).map(|line| format!("第 {line} 行\n")).collect();
        let repo = target(&root, "aurora", &[("a.txt", &content)]);
        fs::write(root.join("secret"), "secret").unwrap();
        let lines = excerpt(&repo.path, "a.txt", 300).unwrap();
        assert_eq!(lines.first().unwrap().number, 292);
        assert_eq!(lines.last().unwrap().number, 420);
        assert!(lines
            .iter()
            .any(|line| line.number == 300 && line.text == "第 300 行"));
        assert!(excerpt(&repo.path, "../secret", 1).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("secret"), repo.path.join("link")).unwrap();
            assert!(excerpt(&repo.path, "link", 1).is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_repository_is_covered_and_title_matches_come_first() {
        let names: Vec<_> = (0..45).map(|index| format!("acme/r{index}")).collect();
        let request = issues_request(&names, "同步");
        let queries: Vec<_> = request["variables"]
            .as_object()
            .unwrap()
            .values()
            .map(|query| query.as_str().unwrap().to_string())
            .collect();
        assert_eq!(queries.len(), 3);
        // 输入的内容不能把范围扩大到工作区以外。
        let escaping = issues_request(&names[..2], "修复) OR \"a");
        assert_eq!(
            escaping["variables"]["q0"],
            r#""修复)" "OR" "a" (repo:acme/r0 OR repo:acme/r1)"#
        );
        for name in &names {
            let scope = format!("repo:{name}");
            assert!(queries
                .iter()
                .any(|query| query.split([' ', '(', ')']).any(|part| part == scope)));
        }

        let node = |kind: &str, number: u64, title: &str, updated: &str| {
            json!({ "__typename": kind, "number": number, "title": title, "updatedAt": updated,
                "state": "OPEN", "pullState": "MERGED", "isDraft": false,
                "repository": { "nameWithOwner": "acme/r1" } })
        };
        let response = json!({ "data": {
            "s0": { "nodes": [node("Issue", 1, "别的", "2026-03-01T00:00:00Z"), null] },
            "s1": { "nodes": [
                node("Issue", 2, "同步很慢", "2026-01-01T00:00:00Z"),
                node("PullRequest", 3, "离线时跳过同步", "2026-02-01T00:00:00Z"),
            ] },
            "s2": null,
        }, "errors": [{ "message": "timeout" }] });
        let found = issue_hits(&response, "同步").unwrap();
        assert!(found.incomplete);
        assert_eq!(
            found
                .hits
                .iter()
                .map(|hit| (hit.number, hit.state))
                .collect::<Vec<_>>(),
            [
                (3, IssueSearchState::Merged),
                (2, IssueSearchState::Open),
                (1, IssueSearchState::Open),
            ]
        );
        assert!(issue_hits(&json!({ "errors": [{ "message": "x" }] }), "同步").is_err());
    }
}
