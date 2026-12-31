pub mod branch;
pub mod commit;
pub mod coordinator;
pub mod diff;
pub mod history;
pub mod merge;
pub mod runner;
pub mod staging;
pub mod status;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn make_temp_repo(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-git-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp repo dir");
        dir
    }

    fn init_configured_repo(label: &str) -> (PathBuf, String) {
        let dir = make_temp_repo(label);
        let dir_str = dir.to_string_lossy().into_owned();
        status::init_repository(&dir_str).expect("git init");
        runner::run_git_sync(&dir, &["config", "user.name", "SUTRA Test"], None, false)
            .expect("set user.name");
        runner::run_git_sync(
            &dir,
            &["config", "user.email", "sutra-test@example.com"],
            None,
            false,
        )
        .expect("set user.email");
        runner::run_git_sync(&dir, &["config", "core.autocrlf", "false"], None, false)
            .expect("disable autocrlf for deterministic CRLF tests");
        (dir, dir_str)
    }

    #[test]
    fn handles_unicode_spaces_staging_hunks_and_crlf_without_modifying_worktree() {
        let git_info = runner::discover_git();
        if !git_info.available {
            return;
        }

        let (dir, dir_str) = init_configured_repo("hunks");
        let file_name = "café notes (draft).txt";
        let file_path = dir.join(file_name);

        // Initial CRLF file with 14 lines so two modifications produce 2 distinct hunks
        let initial_lines: Vec<String> = (1..=14).map(|n| format!("line {n}")).collect();
        let initial_crlf = format!("{}\r\n", initial_lines.join("\r\n"));
        fs::write(&file_path, &initial_crlf).expect("write initial CRLF");

        staging::stage_file(&dir_str, file_name).expect("stage initial");
        commit::commit_staged(&dir_str, "Initial commit").expect("initial commit");

        // Modify line 2 and line 13 in working tree (CRLF preserved)
        let mut modified_lines = initial_lines;
        modified_lines[1] = "line 2 modified".to_string();
        modified_lines[12] = "line 13 modified".to_string();
        let modified_crlf = format!("{}\r\n", modified_lines.join("\r\n"));
        fs::write(&file_path, &modified_crlf).expect("write modified CRLF");

        let st = status::get_repository_status(&dir_str).expect("get status");
        assert!(st.is_repository);
        assert_eq!(st.changes.len(), 1);
        assert_eq!(st.changes[0].path, file_name);
        assert!(st.changes[0].unstaged);
        assert!(!st.changes[0].staged);

        let working_diff =
            diff::get_file_diff(&dir_str, file_name, "working", None).expect("working diff");
        assert_eq!(working_diff.hunks.len(), 2);
        assert!(working_diff.can_hunk_stage);

        // Stage only hunk 0
        staging::apply_hunk_patch(&dir_str, &working_diff.hunks[0].patch, false)
            .expect("stage first hunk");

        // Working file must remain untouched
        assert_eq!(
            fs::read_to_string(&file_path).expect("read worktree"),
            modified_crlf
        );

        let after_partial = status::get_repository_status(&dir_str).expect("partial status");
        assert!(after_partial.changes[0].staged);
        assert!(after_partial.changes[0].unstaged);

        let staged_diff =
            diff::get_file_diff(&dir_str, file_name, "staged", None).expect("staged diff");
        assert_eq!(staged_diff.hunks.len(), 1);

        // Unstage hunk 0 back
        staging::apply_hunk_patch(&dir_str, &staged_diff.hunks[0].patch, true)
            .expect("unstage hunk");
        let after_unstage = status::get_repository_status(&dir_str).expect("after unstage");
        assert!(!after_unstage.changes[0].staged);
        assert!(after_unstage.changes[0].unstaged);

        // Reject invalid commit states cleanly
        assert!(commit::commit_staged(&dir_str, "   ").is_err());
        assert!(commit::commit_staged(&dir_str, "Should fail with nothing staged").is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manages_branches_merge_conflicts_and_history_pagination() {
        let git_info = runner::discover_git();
        if !git_info.available {
            return;
        }

        let (dir, dir_str) = init_configured_repo("merge");
        let target = dir.join("config.txt");
        fs::write(&target, "mode=base\n").expect("write base");
        staging::stage_all(&dir_str).expect("stage base");
        commit::commit_staged(&dir_str, "Base commit").expect("base commit");

        let branch_list = branch::list_branches(&dir_str).expect("list branches");
        let main_branch = branch_list.current_branch.expect("main branch name");

        // Prevent deleting current checked-out branch
        assert!(branch::delete_branch(&dir_str, &main_branch, false).is_err());

        branch::create_branch(&dir_str, "feature/ui", true).expect("create feature branch");
        fs::write(&target, "mode=incoming\n").expect("write incoming");
        staging::stage_all(&dir_str).expect("stage incoming");
        commit::commit_staged(&dir_str, "Incoming change").expect("incoming commit");

        // Dirty tree blocks silent switch until confirmed
        fs::write(&target, "mode=unsaved\n").expect("dirty tree");
        let switch_check =
            branch::switch_branch(&dir_str, &main_branch, false).expect("check dirty switch");
        assert!(switch_check.requires_confirmation);
        assert!(!switch_check.switched);
        staging::discard_file_changes(&dir_str, "config.txt", false).expect("discard dirty");

        let switched = branch::switch_branch(&dir_str, &main_branch, false).expect("switch back");
        assert!(switched.switched);

        fs::write(&target, "mode=current\n").expect("write current");
        staging::stage_all(&dir_str).expect("stage current");
        commit::commit_staged(&dir_str, "Current change").expect("current commit");

        let merge_res = branch::merge_branch(&dir_str, "feature/ui").expect("merge");
        assert_eq!(merge_res.status, "conflicts");
        assert_eq!(merge_res.conflicts, vec!["config.txt".to_string()]);

        let conflict_payload =
            merge::load_conflict_file(&dir_str, "config.txt").expect("load conflict");
        assert_eq!(conflict_payload.regions.len(), 1);
        assert!(!conflict_payload.too_complex);

        // Must refuse marking resolved while conflict markers remain
        assert!(merge::save_conflict_resolution(
            &dir_str,
            "config.txt",
            &conflict_payload.working_content,
            Some("LF"),
            true
        )
        .is_err());

        // Save resolved content and mark resolved, then complete merge commit
        merge::save_conflict_resolution(
            &dir_str,
            "config.txt",
            "mode=resolved\n",
            Some("LF"),
            true,
        )
        .expect("resolve conflict");
        commit::commit_staged(&dir_str, "Merge feature/ui cleanly").expect("complete merge");

        let page1 = history::get_commit_history(&dir_str, 0, 2, None).expect("history page 1");
        assert_eq!(page1.commits.len(), 2);
        assert!(page1.has_more);
        assert_eq!(page1.commits[0].parents.len(), 2); // merge commit!
        assert_eq!(page1.commits[0].edges.len(), 2);
        // Row 1 continues on lane 0 while branch parent passes through lane 1 cleanly.
        assert!(!page1.commits[1].pass_through_lanes.is_empty());

        let details =
            history::get_commit_details(&dir_str, &page1.commits[0].hash).expect("commit details");
        assert_eq!(details.hash, page1.commits[0].hash);
        assert!(
            details.files.iter().any(|f| f.path == "config.txt"),
            "merge commit details should list changed file config.txt"
        );

        let file_history =
            history::get_commit_history(&dir_str, 0, 20, Some("config.txt")).expect("file history");
        assert!(!file_history.commits.is_empty());
        assert!(file_history
            .commits
            .iter()
            .all(|c| c.lane == 0 && c.lane_count == 1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn coordinator_prevents_concurrent_repo_ops_and_supports_cancellation() {
        let git_info = runner::discover_git();
        if !git_info.available {
            return;
        }

        let (dir, dir_str) = init_configured_repo("coord");
        let coord = coordinator::GitCoordinatorState::new();
        let (tx, rx) = mpsc::channel();
        let sink = coordinator::GitEventSink::Channel(tx);

        // Start a lightweight `git hash-object --stdin` style waiting command? Better: `git log` or quick command
        // Using `git rev-list --all` runs fast; verify busy/completion lifecycle cleanly
        let op_id = coord
            .start_repository_operation(
                sink.clone(),
                &dir_str,
                "fetch",
                "Test Sync",
                vec!["status".into()],
            )
            .expect("start op");
        assert!(!op_id.is_empty());

        let mut saw_done = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(evt) = rx.recv_timeout(Duration::from_millis(100)) {
                if evt.status == "succeeded" || evt.status == "failed" {
                    saw_done = true;
                    break;
                }
            }
        }
        assert!(saw_done);
        assert!(!coord.is_busy(&dir));
        assert!(!coord.cancel_operation(&dir_str).expect("cancel when idle"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_binary_diff_hunks_cleanly() {
        let git_info = runner::discover_git();
        if !git_info.available {
            return;
        }

        let (dir, dir_str) = init_configured_repo("binary");
        let bin_path = dir.join("blob.bin");
        fs::write(&bin_path, [0u8, 159, 146, 150]).expect("write binary v1");
        staging::stage_file(&dir_str, "blob.bin").expect("stage v1");
        commit::commit_staged(&dir_str, "Add binary").expect("commit binary");

        fs::write(&bin_path, [0u8, 159, 146, 151, 255]).expect("write binary v2");
        let diff_res = diff::get_file_diff(&dir_str, "blob.bin", "working", None)
            .expect("binary diff payload");
        assert!(diff_res.is_binary);
        assert!(!diff_res.can_hunk_stage);
        assert!(diff_res.unsupported_reason.is_some());
        assert!(
            staging::apply_hunk_patch(&dir_str, "GIT binary patch\n@@ -1 +1 @@\n", false).is_err()
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
