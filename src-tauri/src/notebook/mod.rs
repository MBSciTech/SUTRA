pub mod discovery;
pub mod manager;
pub mod remote;

#[cfg(test)]
mod tests {
    use super::discovery::discover_notebook_environment;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    #[test]
    fn discovers_environment_and_runs_real_jupyter_kernel_if_installed() {
        let status = discover_notebook_environment(None);
        // Should always return structured guidance or kernels cleanly without panicking
        if !status.jupyter_ready {
            assert!(!status.guidance.is_empty());
            return;
        }

        let bridge_py = status
            .bridge_python
            .expect("bridge_python when jupyter_ready");
        let kernel = status
            .kernels
            .iter()
            .find(|k| k.is_ready)
            .expect("ready kernel");

        let temp_script =
            std::env::temp_dir().join(format!("sutra-notebook-test-{}.py", std::process::id()));
        std::fs::write(&temp_script, include_str!("kernel_bridge.py"))
            .expect("write bridge script");

        let mut cmd = Command::new(&bridge_py);
        cmd.arg("-u")
            .arg(&temp_script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().expect("spawn jupyter bridge");
        let mut stdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");

        let start_msg = serde_json::json!({
            "type": "start",
            "kernelName": kernel.name,
            "pythonExecutable": kernel.python_executable,
            "preferPythonExec": kernel.name.starts_with("python-env:"),
        });
        writeln!(stdin, "{start_msg}").expect("send start");
        writeln!(
            stdin,
            "{}",
            serde_json::json!({
                "type": "execute",
                "requestId": "req-1",
                "cellId": "cell-1",
                "code": "print('SUTRA_KERNEL_' + str(21 * 2))"
            })
        )
        .expect("send execute");
        stdin.flush().expect("flush");

        let mut reader = BufReader::new(stdout);
        let mut saw_output = false;
        let mut saw_reply = false;
        for _ in 0..80 {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("read line");
            if n == 0 {
                break;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "output"
                    && val
                        .pointer("/output/text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .contains("SUTRA_KERNEL_42")
                {
                    saw_output = true;
                }
                if kind == "execute_reply"
                    && val.get("requestId").and_then(|v| v.as_str()) == Some("req-1")
                {
                    assert_eq!(val.get("status").and_then(|v| v.as_str()), Some("ok"));
                    assert_eq!(val.get("executionCount").and_then(|v| v.as_i64()), Some(1));
                    saw_reply = true;
                    break;
                }
            }
        }

        let _ = writeln!(stdin, "{}", serde_json::json!({"type": "shutdown"}));
        let _ = stdin.flush();
        let _ = child.wait();
        let _ = std::fs::remove_file(&temp_script);

        assert!(
            saw_output,
            "expected SUTRA_KERNEL_42 stream output from Jupyter ZMQ kernel"
        );
        assert!(saw_reply, "expected execute_reply from Jupyter ZMQ kernel");
    }
}
