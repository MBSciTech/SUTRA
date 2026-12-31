use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::run_git_sync;
use crate::git::status::resolve_repo_root_and_git_dir;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitGraphEdge {
    pub from_lane: usize,
    pub to_lane: usize,
    pub target_hash: String,
    pub is_merge: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitSummary {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub timestamp: i64,
    pub subject: String,
    pub refs: Vec<String>,
    pub lane: usize,
    pub lane_count: usize,
    pub pass_through_lanes: Vec<usize>,
    pub incoming_lanes: Vec<usize>,
    pub edges: Vec<GitGraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHistoryPage {
    pub commits: Vec<GitCommitSummary>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitFileChange {
    pub path: String,
    pub additions: String,
    pub deletions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitDetails {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub timestamp: i64,
    pub subject: String,
    pub body: String,
    pub files: Vec<GitCommitFileChange>,
}

fn assign_linear_file_lanes(commits: &mut [GitCommitSummary], has_prev: bool, has_more: bool) {
    let total = commits.len();
    for idx in 0..total {
        let next_hash = if idx + 1 < total {
            Some(commits[idx + 1].hash.clone())
        } else if has_more {
            commits[idx].parents.first().cloned()
        } else {
            None
        };
        let commit = &mut commits[idx];
        commit.lane = 0;
        commit.lane_count = 1;
        commit.pass_through_lanes.clear();
        commit.incoming_lanes = if idx > 0 || has_prev {
            vec![0]
        } else {
            Vec::new()
        };
        commit.edges = match next_hash {
            Some(target_hash) => vec![GitGraphEdge {
                from_lane: 0,
                to_lane: 0,
                target_hash,
                is_merge: false,
            }],
            None => Vec::new(),
        };
    }
}

fn assign_commit_lanes(commits: &mut [GitCommitSummary]) {
    let mut active_lanes: Vec<Option<String>> = Vec::new();

    for commit in commits.iter_mut() {
        let len_before = active_lanes.len();
        let mut incoming_lanes = Vec::new();
        let mut pass_through_lanes = Vec::new();

        for (idx, slot) in active_lanes.iter().enumerate() {
            match slot.as_deref() {
                Some(h) if h == commit.hash.as_str() => incoming_lanes.push(idx),
                Some(_) => pass_through_lanes.push(idx),
                None => {}
            }
        }

        let lane = if let Some(&first_in) = incoming_lanes.first() {
            first_in
        } else if let Some(free) = active_lanes.iter().position(|slot| slot.is_none()) {
            active_lanes[free] = Some(commit.hash.clone());
            free
        } else {
            active_lanes.push(Some(commit.hash.clone()));
            active_lanes.len() - 1
        };

        // Free any duplicate slots already waiting for this commit hash.
        for (idx, slot) in active_lanes.iter_mut().enumerate() {
            if idx != lane && slot.as_deref() == Some(commit.hash.as_str()) {
                *slot = None;
            }
        }

        let mut edges = Vec::new();
        if commit.parents.is_empty() {
            active_lanes[lane] = None;
        } else {
            // First parent continues directly on this commit's lane.
            let first_parent = &commit.parents[0];
            active_lanes[lane] = Some(first_parent.clone());
            edges.push(GitGraphEdge {
                from_lane: lane,
                to_lane: lane,
                target_hash: first_parent.clone(),
                is_merge: false,
            });

            // Additional merge parents connect to existing lanes or allocate new lanes.
            for parent in commit.parents.iter().skip(1) {
                let target_lane = if let Some(existing) = active_lanes
                    .iter()
                    .position(|slot| slot.as_deref() == Some(parent.as_str()))
                {
                    existing
                } else if let Some(free) = active_lanes.iter().position(|slot| slot.is_none()) {
                    active_lanes[free] = Some(parent.clone());
                    free
                } else {
                    active_lanes.push(Some(parent.clone()));
                    active_lanes.len() - 1
                };
                edges.push(GitGraphEdge {
                    from_lane: lane,
                    to_lane: target_lane,
                    target_hash: parent.clone(),
                    is_merge: true,
                });
            }
        }

        let len_after = active_lanes.len();

        // Trim trailing empty lanes so graph width stays compact.
        while active_lanes.last().is_some_and(|s| s.is_none()) {
            active_lanes.pop();
        }

        commit.lane = lane;
        commit.lane_count = len_before.max(len_after).max(lane + 1);
        commit.pass_through_lanes = pass_through_lanes;
        commit.incoming_lanes = incoming_lanes;
        commit.edges = edges;
    }
}

pub fn get_commit_history(
    workspace_raw: &str,
    skip: usize,
    limit: usize,
    file_path: Option<&str>,
) -> Result<GitHistoryPage, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };

    let head_check = run_git_sync(&repo_root, &["rev-parse", "--verify", "HEAD"], None, true)?;
    if !head_check.success {
        return Ok(GitHistoryPage {
            commits: Vec::new(),
            has_more: false,
        });
    }

    let clamped_limit = limit.clamp(1, 200);
    let fetch_count = clamped_limit + 1;
    let skip_arg = format!("--skip={skip}");
    let count_arg = format!("--max-count={fetch_count}");
    let format_arg = "--format=%H\x1f%P\x1f%an\x1f%ae\x1f%at\x1f%s\x1f%D\x1e";

    let trimmed_file = file_path.map(str::trim).filter(|s| !s.is_empty());
    let mut args = vec!["log", &skip_arg, &count_arg, format_arg];
    if let Some(fp) = trimmed_file {
        args.push("--follow");
        args.push("--");
        args.push(fp);
    } else {
        args.insert(1, "--all");
    }

    let out = run_git_sync(&repo_root, &args, None, true)?;
    if !out.success {
        return Err(out.combined_error_message());
    }

    let raw = out.stdout_lossy();
    let mut commits = Vec::new();
    for rec in raw.split('\x1e') {
        let trimmed = rec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let fields: Vec<&str> = trimmed.split('\x1f').collect();
        if fields.len() < 7 {
            continue;
        }
        let hash = fields[0].trim().to_string();
        let short_hash = hash.chars().take(7).collect();
        let parents: Vec<String> = fields[1]
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let author_name = fields[2].to_string();
        let author_email = fields[3].to_string();
        let timestamp = fields[4].trim().parse::<i64>().unwrap_or(0);
        let subject = fields[5].to_string();
        let refs: Vec<String> = fields[6]
            .split(',')
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(ToString::to_string)
            .collect();

        commits.push(GitCommitSummary {
            hash,
            short_hash,
            parents,
            author_name,
            author_email,
            timestamp,
            subject,
            refs,
            lane: 0,
            lane_count: 1,
            pass_through_lanes: Vec::new(),
            incoming_lanes: Vec::new(),
            edges: Vec::new(),
        });
    }

    let has_more = commits.len() > clamped_limit;
    if has_more {
        commits.truncate(clamped_limit);
    }

    if trimmed_file.is_some() {
        assign_linear_file_lanes(&mut commits, skip > 0, has_more);
    } else {
        assign_commit_lanes(&mut commits);
    }

    Ok(GitHistoryPage { commits, has_more })
}

pub fn get_commit_details(workspace_raw: &str, hash: &str) -> Result<GitCommitDetails, String> {
    let trimmed_hash = hash.trim();
    if trimmed_hash.is_empty() {
        return Err("Commit hash cannot be empty.".to_string());
    }
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };

    let format_arg = "--format=%H\x1f%P\x1f%an\x1f%ae\x1f%at\x1f%s\x1f%b\x1e";
    let out = run_git_sync(
        &repo_root,
        &[
            "show",
            "--numstat",
            "-m",
            "--first-parent",
            format_arg,
            trimmed_hash,
        ],
        None,
        true,
    )?;

    if !out.success {
        return Err(out.combined_error_message());
    }

    let text = out.stdout_lossy();
    let Some((header_raw, stats_raw)) = text.split_once('\x1e') else {
        return Err("Unexpected git show output format.".to_string());
    };

    let fields: Vec<&str> = header_raw.split('\x1f').collect();
    if fields.len() < 7 {
        return Err("Incomplete commit metadata returned by Git.".to_string());
    }

    let full_hash = fields[0].trim().to_string();
    let short_hash = full_hash.chars().take(7).collect();
    let parents: Vec<String> = fields[1]
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    let author_name = fields[2].to_string();
    let author_email = fields[3].to_string();
    let timestamp = fields[4].trim().parse::<i64>().unwrap_or(0);
    let subject = fields[5].trim().to_string();
    let body = fields[6].trim().to_string();

    let mut files = Vec::new();
    for line in stats_raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.splitn(3, '\t').collect();
        if cols.len() == 3 {
            files.push(GitCommitFileChange {
                additions: cols[0].to_string(),
                deletions: cols[1].to_string(),
                path: cols[2].to_string(),
            });
        }
    }

    Ok(GitCommitDetails {
        hash: full_hash,
        short_hash,
        parents,
        author_name,
        author_email,
        timestamp,
        subject,
        body,
        files,
    })
}
