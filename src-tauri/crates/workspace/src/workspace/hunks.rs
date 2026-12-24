//! 按段暂存、取消暂存与丢弃。

use std::path::Path;

use lilia_github_contracts::commits::RepoHunkAction;
use lilia_github_git::{git_command_bytes, git_command_with_input};

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::operations::OperationKind;
use crate::workspace::repos::{run_repo_blocking, selected_repo_files};
use crate::workspace::settings::repo_path_by_id;

const CHANGED: &str = "文件内容已经变化，请查看最新的差异后再操作";

/// 界面显示的差异与按段操作使用的补丁必须是同一份,不受用户的 Git 显示设置影响。
pub(super) fn file_diff_args(cached: bool, file: &str) -> Vec<&str> {
    let mut args = vec![
        "--literal-pathspecs",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--unified=3",
    ];
    if cached {
        args.push("--cached");
    }
    args.extend(["--", file]);
    args
}

/// `diff` 是用户看到的差异,`hunk` 是其中的第几段。差异已经变化时不执行。
pub async fn repo_apply_hunk(
    app: AppHandle,
    repo_id: String,
    file: String,
    diff: String,
    hunk: usize,
    action: RepoHunkAction,
) -> Result<(), String> {
    let label = match action {
        RepoHunkAction::Stage => "暂存",
        RepoHunkAction::Unstage => "取消暂存",
        RepoHunkAction::Discard => "丢弃",
    };
    run_repo_blocking(
        app.clone(),
        repo_id.clone(),
        OperationKind::LocalWrite,
        label,
        move || {
            let path = repo_path_by_id(&app, &repo_id)?;
            for file in selected_repo_files(&path, vec![file])? {
                apply_hunk(&path, &file, &diff, hunk, action)?;
            }
            Ok(())
        },
    )
    .await
}

fn apply_hunk(
    path: &Path,
    file: &str,
    diff: &str,
    hunk: usize,
    action: RepoHunkAction,
) -> Result<(), String> {
    let current = git_command_bytes(
        path,
        &file_diff_args(action == RepoHunkAction::Unstage, file),
    )?;
    if String::from_utf8_lossy(&current).trim() != diff.trim() {
        return Err(CHANGED.to_string());
    }
    if current
        .split(|byte| *byte == b'\n')
        .filter(|line| line.starts_with(b"diff --git "))
        .count()
        > 1
    {
        return Err("文件类型已经变化，只能整个处理".to_string());
    }
    let patch = single_hunk(&current, hunk).ok_or(CHANGED)?;
    let mut args = vec!["apply", "--whitespace=nowarn"];
    args.extend(match action {
        RepoHunkAction::Stage => &["--cached"][..],
        RepoHunkAction::Unstage => &["--cached", "--reverse"],
        RepoHunkAction::Discard => &["--reverse"],
    });
    args.push("-");
    git_command_with_input(path, &args, &patch)
}

/// 只含一段的补丁。文件权限的变化不属于任何一段,留给整个文件的操作。
fn single_hunk(patch: &[u8], index: usize) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = patch.split_inclusive(|byte| *byte == b'\n').collect();
    // 段内的每一行都以空格、加号、减号或反斜杠开头,不会误认。
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with(b"@@ "))
        .map(|(index, _)| index)
        .collect();
    let start = *starts.get(index)?;
    let end = starts.get(index + 1).copied().unwrap_or(lines.len());
    let header = lines[..starts[0]]
        .iter()
        .filter(|line| !line.starts_with(b"old mode ") && !line.starts_with(b"new mode "));
    Some(
        header
            .chain(&lines[start..end])
            .copied()
            .collect::<Vec<_>>()
            .concat(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{git_stdout, init_git_repo, run_git, temp_dir};
    use std::fs;
    use std::path::PathBuf;

    const ORIGINAL: &str =
        "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n";

    fn repository(name: &str, content: &[u8]) -> PathBuf {
        let path = temp_dir(name);
        init_git_repo(&path);
        // Windows 上的 Git 默认会转换换行。
        run_git(&path, &["config", "core.autocrlf", "false"]);
        fs::write(path.join("a.txt"), content).unwrap();
        run_git(&path, &["add", "."]);
        run_git(&path, &["commit", "-q", "-m", "base"]);
        path
    }

    fn diff(path: &Path, cached: bool) -> String {
        String::from_utf8_lossy(&git_command_bytes(path, &file_diff_args(cached, "a.txt")).unwrap())
            .into_owned()
    }

    fn index(path: &Path) -> Vec<u8> {
        git_command_bytes(path, &["show", ":a.txt"]).unwrap()
    }

    #[test]
    fn one_hunk_moves_between_the_index_and_the_working_tree() {
        let path = repository("hunks-move", ORIGINAL.as_bytes());
        // 行数变化让后面一段的位置发生偏移。
        let edited = ORIGINAL
            .replace("\n2\n", "\n2\n2a\n2b\n")
            .replace("\n19\n", "\n十九\n");
        fs::write(path.join("a.txt"), &edited).unwrap();

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            1,
            RepoHunkAction::Stage,
        )
        .unwrap();
        assert_eq!(
            index(&path),
            ORIGINAL.replace("\n19\n", "\n十九\n").as_bytes()
        );
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), edited);

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Stage,
        )
        .unwrap();
        assert_eq!(index(&path), edited.as_bytes());

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, true),
            1,
            RepoHunkAction::Unstage,
        )
        .unwrap();
        assert_eq!(
            index(&path),
            ORIGINAL.replace("\n2\n", "\n2\n2a\n2b\n").as_bytes()
        );

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Discard,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(path.join("a.txt")).unwrap(),
            ORIGINAL.replace("\n2\n", "\n2\n2a\n2b\n")
        );
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_diff_that_no_longer_matches_the_file_changes_nothing() {
        let path = repository("hunks-stale", ORIGINAL.as_bytes());
        fs::write(path.join("a.txt"), ORIGINAL.replace("\n2\n", "\n二\n")).unwrap();
        let seen = diff(&path, false);
        fs::write(path.join("a.txt"), ORIGINAL.replace("\n2\n", "\n贰\n")).unwrap();

        assert!(apply_hunk(&path, "a.txt", &seen, 0, RepoHunkAction::Stage).is_err());
        assert_eq!(index(&path), ORIGINAL.as_bytes());
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn encodings_line_endings_and_display_settings_survive() {
        let content = b"-- \xb1\xea\xcc\xe2\r\nsame\r\nlast".to_vec();
        let path = repository("hunks-bytes", &content);
        for (key, value) in [
            ("diff.noprefix", "true"),
            ("color.ui", "always"),
            ("diff.context", "0"),
            ("apply.whitespace", "error"),
        ] {
            run_git(&path, &["config", key, value]);
        }
        let edited = b"-- \xb1\xea \r\nsame\r\nlast\r\nmore \t".to_vec();
        fs::write(path.join("a.txt"), &edited).unwrap();

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Stage,
        )
        .unwrap();
        assert_eq!(index(&path), edited);
        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, true),
            0,
            RepoHunkAction::Unstage,
        )
        .unwrap();
        assert_eq!(index(&path), content);
        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Discard,
        )
        .unwrap();
        assert_eq!(fs::read(path.join("a.txt")).unwrap(), content);
        fs::remove_dir_all(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_replaced_by_a_file_is_only_handled_as_a_whole() {
        let path = repository("hunks-type", ORIGINAL.as_bytes());
        fs::remove_file(path.join("a.txt")).unwrap();
        std::os::unix::fs::symlink("elsewhere", path.join("a.txt")).unwrap();
        for hunk in [0, 1] {
            assert!(apply_hunk(
                &path,
                "a.txt",
                &diff(&path, false),
                hunk,
                RepoHunkAction::Stage
            )
            .is_err());
        }
        assert_eq!(index(&path), ORIGINAL.as_bytes());
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn windows_line_endings_kept_only_on_disk_can_be_discarded() {
        let path = temp_dir("hunks-autocrlf");
        init_git_repo(&path);
        run_git(&path, &["config", "core.autocrlf", "true"]);
        let on_disk = ORIGINAL.replace('\n', "\r\n");
        fs::write(path.join("a.txt"), &on_disk).unwrap();
        run_git(&path, &["add", "."]);
        run_git(&path, &["commit", "-q", "-m", "base"]);
        fs::write(path.join("a.txt"), on_disk.replace("\n2\r", "\n二\r")).unwrap();

        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Discard,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), on_disk);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn new_and_deleted_files_can_be_unstaged() {
        let path = repository("hunks-whole", ORIGINAL.as_bytes());
        fs::remove_file(path.join("a.txt")).unwrap();
        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, false),
            0,
            RepoHunkAction::Stage,
        )
        .unwrap();
        assert_eq!(git_stdout(&path, &["ls-files"]), "");
        apply_hunk(
            &path,
            "a.txt",
            &diff(&path, true),
            0,
            RepoHunkAction::Unstage,
        )
        .unwrap();
        assert_eq!(index(&path), ORIGINAL.as_bytes());
        fs::remove_dir_all(path).unwrap();
    }
}
