use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotebookKernelSpec {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub language: String,
    pub python_executable: Option<String>,
    pub argv: Vec<String>,
    pub resource_dir: Option<String>,
    pub source: String,
    pub has_ipykernel: bool,
    pub has_jupyter_client: bool,
    pub is_ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotebookEnvironmentStatus {
    pub kernels: Vec<NotebookKernelSpec>,
    pub bridge_python: Option<String>,
    pub jupyter_ready: bool,
    pub guidance: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawKernelJson {
    argv: Option<Vec<String>>,
    display_name: Option<String>,
    language: Option<String>,
}

fn configure_hidden(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
}

fn probe_python_capabilities(python_path: &Path) -> (bool, bool, Option<String>, Option<String>) {
    let script = r#"import importlib.util, json, sys
print(json.dumps({
  "executable": sys.executable,
  "version": f"{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}",
  "ipykernel": importlib.util.find_spec("ipykernel") is not None,
  "jupyter_client": importlib.util.find_spec("jupyter_client") is not None
}))"#;

    let mut cmd = Command::new(python_path);
    cmd.args(["-c", script]);
    configure_hidden(&mut cmd);

    let Ok(output) = cmd.output() else {
        return (false, false, None, None);
    };
    if !output.status.success() {
        return (false, false, None, None);
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
        return (false, false, None, None);
    };

    let has_ipy = val
        .get("ipykernel")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let has_jc = val
        .get("jupyter_client")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let exe = val
        .get("executable")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let ver = val
        .get("version")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);

    (has_ipy, has_jc, exe, ver)
}

fn collect_jupyter_kernelspec_dirs(workspace_root: Option<&str>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(extra) = std::env::var("JUPYTER_PATH") {
        for p in std::env::split_paths(&extra) {
            dirs.push(p.join("kernels"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("jupyter").join("kernels"));
        }
        if let Ok(programdata) = std::env::var("PROGRAMDATA") {
            dirs.push(PathBuf::from(programdata).join("jupyter").join("kernels"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(
                PathBuf::from(home)
                    .join("Library")
                    .join("Jupyter")
                    .join("kernels"),
            );
        }
        dirs.push(PathBuf::from("/usr/local/share/jupyter/kernels"));
        dirs.push(PathBuf::from("/opt/homebrew/share/jupyter/kernels"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("jupyter")
                    .join("kernels"),
            );
        }
        dirs.push(PathBuf::from("/usr/local/share/jupyter/kernels"));
        dirs.push(PathBuf::from("/usr/share/jupyter/kernels"));
    }

    if let Ok(conda) = std::env::var("CONDA_PREFIX") {
        dirs.push(
            PathBuf::from(conda)
                .join("share")
                .join("jupyter")
                .join("kernels"),
        );
    }
    if let Ok(venv) = std::env::var("VIRTUAL_ENV") {
        dirs.push(
            PathBuf::from(venv)
                .join("share")
                .join("jupyter")
                .join("kernels"),
        );
    }

    if let Some(ws) = workspace_root {
        let ws_path = Path::new(ws);
        for venv_name in [".venv", "venv"] {
            dirs.push(
                ws_path
                    .join(venv_name)
                    .join("share")
                    .join("jupyter")
                    .join("kernels"),
            );
        }
    }

    dirs
}

fn collect_python_candidates(workspace_root: Option<&str>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(ws) = workspace_root {
        let ws_path = Path::new(ws);
        for venv_name in [".venv", "venv"] {
            #[cfg(target_os = "windows")]
            candidates.push(ws_path.join(venv_name).join("Scripts").join("python.exe"));
            #[cfg(not(target_os = "windows"))]
            candidates.push(ws_path.join(venv_name).join("bin").join("python"));
        }
    }

    if let Ok(venv) = std::env::var("VIRTUAL_ENV") {
        #[cfg(target_os = "windows")]
        candidates.push(PathBuf::from(venv).join("Scripts").join("python.exe"));
        #[cfg(not(target_os = "windows"))]
        candidates.push(PathBuf::from(venv).join("bin").join("python"));
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        #[cfg(target_os = "windows")]
        let names = ["python.exe", "python3.exe"];
        #[cfg(not(target_os = "windows"))]
        let names = ["python3", "python"];

        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let py_root = PathBuf::from(local_app).join("Programs").join("Python");
            if let Ok(entries) = fs::read_dir(py_root) {
                for entry in entries.flatten() {
                    let exe = entry.path().join("python.exe");
                    if exe.is_file() {
                        candidates.push(exe);
                    }
                }
            }
        }
    }

    candidates
}

fn canonical_dedup_key(path: &str) -> String {
    #[cfg(windows)]
    {
        path.replace('\\', "/").to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        path.to_string()
    }
}

pub fn discover_notebook_environment(workspace_root: Option<&str>) -> NotebookEnvironmentStatus {
    let mut kernels = Vec::new();
    let mut seen_pythons = HashSet::new();
    let mut seen_kernel_names = HashSet::new();
    let mut bridge_python: Option<String> = None;

    // 1. Discover Python interpreters first so we know bridge availability (`jupyter_client`)
    for candidate in collect_python_candidates(workspace_root) {
        if !candidate.is_file() {
            continue;
        }
        let (has_ipy, has_jc, resolved_exe, version) = probe_python_capabilities(&candidate);
        let Some(exe) = resolved_exe else {
            continue;
        };
        let dedup = canonical_dedup_key(&exe);
        if !seen_pythons.insert(dedup) {
            continue;
        }

        if has_jc && bridge_python.is_none() {
            bridge_python = Some(exe.clone());
        }

        let ver_label = version.unwrap_or_else(|| "unknown".to_string());
        let id = format!("python-env:{}", exe);
        kernels.push(NotebookKernelSpec {
            id,
            name: format!("python-env:{exe}"),
            display_name: format!("Python {ver_label}"),
            language: "python".to_string(),
            python_executable: Some(exe.clone()),
            argv: vec![
                exe,
                "-m".to_string(),
                "ipykernel_launcher".to_string(),
                "-f".to_string(),
                "{connection_file}".to_string(),
            ],
            resource_dir: None,
            source: "python-env".to_string(),
            has_ipykernel: has_ipy,
            has_jupyter_client: has_jc,
            is_ready: has_ipy,
        });
    }

    // 2. Scan registered Jupyter kernelspec directories (`kernel.json`)
    for ks_root in collect_jupyter_kernelspec_dirs(workspace_root) {
        let Ok(entries) = fs::read_dir(&ks_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let ks_dir = entry.path();
            if !ks_dir.is_dir() {
                continue;
            }
            let Some(kernel_name) = ks_dir
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
            else {
                continue;
            };
            let kernel_json_path = ks_dir.join("kernel.json");
            let Ok(raw_json) = fs::read_to_string(&kernel_json_path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<RawKernelJson>(&raw_json) else {
                continue;
            };
            if !seen_kernel_names.insert(kernel_name.clone()) {
                continue;
            }
            let argv = parsed.argv.unwrap_or_default();
            let exe = argv.first().filter(|arg| !arg.is_empty()).cloned();
            let (has_ipy, has_jc) = if let Some(ref py_exe) = exe {
                let p = Path::new(py_exe);
                if p.is_file() {
                    let (ipy, jc, _, _) = probe_python_capabilities(p);
                    if jc && bridge_python.is_none() {
                        bridge_python = Some(py_exe.clone());
                    }
                    (ipy, jc)
                } else {
                    (false, false)
                }
            } else {
                (false, false)
            };

            let display_name = parsed.display_name.unwrap_or_else(|| kernel_name.clone());
            let language = parsed.language.unwrap_or_else(|| "python".to_string());
            let is_ready =
                (has_ipy || !language.eq_ignore_ascii_case("python")) && bridge_python.is_some();

            kernels.push(NotebookKernelSpec {
                id: format!("kernelspec:{kernel_name}"),
                name: kernel_name,
                display_name,
                language,
                python_executable: exe,
                argv,
                resource_dir: Some(ks_dir.to_string_lossy().into_owned()),
                source: "kernelspec".to_string(),
                has_ipykernel: has_ipy || bridge_python.is_some(),
                has_jupyter_client: has_jc,
                is_ready,
            });
        }
    }

    // Refine python-env readiness based on whether a jupyter_client bridge is available
    for k in &mut kernels {
        if k.source == "python-env" {
            k.is_ready = k.has_ipykernel && bridge_python.is_some();
        }
    }

    // Sort kernelspecs / ready kernels before unready python environments
    kernels.sort_by(|a, b| {
        b.is_ready
            .cmp(&a.is_ready)
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let has_ready_kernel = kernels.iter().any(|k| k.is_ready);
    let jupyter_ready = bridge_python.is_some() && has_ready_kernel;

    let mut guidance = Vec::new();
    if kernels.is_empty() {
        guidance.push(
            "No Python interpreter was detected on PATH. Install Python 3 and rerun kernel discovery.".to_string(),
        );
    } else if bridge_python.is_none() {
        guidance.push(
            "Install Jupyter kernel packages in your Python environment: pip install ipykernel jupyter_client"
                .to_string(),
        );
    } else if !has_ready_kernel {
        guidance.push(
            "Install ipykernel in the target Python environment: python -m pip install ipykernel"
                .to_string(),
        );
    }

    NotebookEnvironmentStatus {
        kernels,
        bridge_python,
        jupyter_ready,
        guidance,
    }
}
