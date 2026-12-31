import json
import os
import queue
import sys
import threading
import traceback

try:
    from jupyter_client import KernelManager
except Exception as exc:
    sys.stdout.write(
        json.dumps(
            {
                "type": "fatal",
                "message": f"Missing jupyter_client runtime: {exc}",
            },
            ensure_ascii=False,
        )
        + "\n"
    )
    sys.stdout.flush()
    sys.exit(2)


WRITE_LOCK = threading.Lock()
REQUEST_MAP_LOCK = threading.Lock()
REQUEST_META = {}


def emit(payload: dict) -> None:
    line = json.dumps(payload, ensure_ascii=False)
    with WRITE_LOCK:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


class CustomPythonKernelManager(KernelManager):
    def __init__(self, python_executable: str, **kwargs):
        super().__init__(**kwargs)
        self._custom_python = python_executable

    def format_kernel_cmd(self, extra_arguments=None):
        cmd = [
            self._custom_python,
            "-m",
            "ipykernel_launcher",
            "-f",
            self.connection_file,
        ]
        if extra_arguments:
            cmd.extend(extra_arguments)
        return cmd


def normalize_output_msg(msg_type: str, content: dict) -> dict | None:
    if msg_type == "stream":
        return {
            "output_type": "stream",
            "name": content.get("name", "stdout"),
            "text": content.get("text", ""),
        }
    if msg_type in ("execute_result", "display_data"):
        out = {
            "output_type": msg_type,
            "data": content.get("data", {}),
            "metadata": content.get("metadata", {}),
        }
        if msg_type == "execute_result" and "execution_count" in content:
            out["execution_count"] = content.get("execution_count")
        return out
    if msg_type == "error":
        return {
            "output_type": "error",
            "ename": content.get("ename", "Error"),
            "evalue": content.get("evalue", ""),
            "traceback": content.get("traceback", []),
        }
    return None


def main() -> None:
    km = None
    kc = None
    stop_event = threading.Event()
    exec_queue: queue.Queue = queue.Queue()
    iopub_thread = None

    def iopub_loop(client):
        while not stop_event.is_set():
            try:
                msg = client.get_iopub_msg(timeout=0.25)
            except queue.Empty:
                continue
            except Exception:
                if not stop_event.is_set():
                    break
                continue

            msg_type = msg.get("msg_type", "")
            parent_id = msg.get("parent_header", {}).get("msg_id")
            content = msg.get("content", {})

            with REQUEST_MAP_LOCK:
                meta = REQUEST_META.get(parent_id)

            if msg_type == "status":
                exec_state = content.get("execution_state", "idle")
                emit(
                    {
                        "type": "status",
                        "status": "busy" if exec_state == "busy" else "idle",
                    }
                )
                if exec_state == "idle" and meta and meta.get("shell_done"):
                    if meta.get("done_event"):
                        meta["done_event"].set()
                continue

            if not meta:
                continue

            if msg_type == "clear_output":
                emit(
                    {
                        "type": "clear_output",
                        "requestId": meta["requestId"],
                        "cellId": meta["cellId"],
                        "wait": bool(content.get("wait", False)),
                    }
                )
                continue

            normalized = normalize_output_msg(msg_type, content)
            if normalized is not None:
                emit(
                    {
                        "type": "output",
                        "requestId": meta["requestId"],
                        "cellId": meta["cellId"],
                        "output": normalized,
                    }
                )

    def executor_loop():
        while not stop_event.is_set():
            try:
                item = exec_queue.get(timeout=0.25)
            except queue.Empty:
                continue

            if item is None:
                break

            req_id = item["requestId"]
            cell_id = item["cellId"]
            code = item["code"]

            if kc is None:
                emit(
                    {
                        "type": "execute_reply",
                        "requestId": req_id,
                        "cellId": cell_id,
                        "status": "error",
                        "executionCount": None,
                        "error": "Kernel is not running.",
                    }
                )
                continue

            done_event = threading.Event()
            try:
                emit({"type": "status", "status": "busy"})
                msg_id = kc.execute(code, store_history=True)
                with REQUEST_MAP_LOCK:
                    REQUEST_META[msg_id] = {
                        "requestId": req_id,
                        "cellId": cell_id,
                        "shell_done": False,
                        "done_event": done_event,
                    }

                reply = None
                while not stop_event.is_set():
                    try:
                        candidate = kc.get_shell_msg(timeout=0.25)
                    except queue.Empty:
                        continue
                    if candidate.get("parent_header", {}).get("msg_id") == msg_id:
                        reply = candidate.get("content", {})
                        break

                with REQUEST_MAP_LOCK:
                    if msg_id in REQUEST_META:
                        REQUEST_META[msg_id]["shell_done"] = True

                # Brief drain wait for trailing iopub idle status
                done_event.wait(timeout=0.35)

                with REQUEST_MAP_LOCK:
                    REQUEST_META.pop(msg_id, None)

                reply = reply or {}
                emit(
                    {
                        "type": "execute_reply",
                        "requestId": req_id,
                        "cellId": cell_id,
                        "status": reply.get("status", "ok"),
                        "executionCount": reply.get("execution_count"),
                        "error": reply.get("evalue"),
                    }
                )
            except Exception as exc:
                emit(
                    {
                        "type": "execute_reply",
                        "requestId": req_id,
                        "cellId": cell_id,
                        "status": "error",
                        "executionCount": None,
                        "error": str(exc),
                    }
                )
            finally:
                emit({"type": "status", "status": "idle"})

    exec_thread = threading.Thread(target=executor_loop, daemon=True)
    exec_thread.start()

    while True:
        raw_line = sys.stdin.readline()
        if not raw_line:
            break
        line = raw_line.strip()
        if not line:
            continue
        try:
            cmd = json.loads(line)
        except Exception as exc:
            emit({"type": "error", "message": f"Invalid command JSON: {exc}"})
            continue

        ctype = cmd.get("type")
        try:
            if ctype == "start":
                kernel_name = cmd.get("kernelName") or "python3"
                python_exec = cmd.get("pythonExecutable")
                cwd = cmd.get("cwd")
                emit({"type": "status", "status": "starting"})
                if python_exec and (
                    kernel_name.startswith("python-env:") or cmd.get("preferPythonExec")
                ):
                    km = CustomPythonKernelManager(python_exec)
                else:
                    km = KernelManager(kernel_name=kernel_name)
                start_kwargs = {}
                if cwd and os.path.isdir(cwd):
                    start_kwargs["cwd"] = cwd
                km.start_kernel(**start_kwargs)
                kc = km.client()
                kc.start_channels()
                kc.wait_for_ready(timeout=25)
                iopub_thread = threading.Thread(
                    target=iopub_loop, args=(kc,), daemon=True
                )
                iopub_thread.start()
                emit(
                    {
                        "type": "status",
                        "status": "idle",
                        "kernelName": kernel_name,
                    }
                )
            elif ctype == "execute":
                exec_queue.put(
                    {
                        "requestId": cmd.get("requestId", ""),
                        "cellId": cmd.get("cellId", ""),
                        "code": cmd.get("code", ""),
                    }
                )
            elif ctype == "interrupt":
                if km is not None:
                    km.interrupt_kernel()
            elif ctype == "restart":
                if km is not None:
                    emit({"type": "status", "status": "restarting"})
                    while not exec_queue.empty():
                        try:
                            dropped = exec_queue.get_nowait()
                            if dropped is not None:
                                emit(
                                    {
                                        "type": "execute_reply",
                                        "requestId": dropped.get("requestId", ""),
                                        "cellId": dropped.get("cellId", ""),
                                        "status": "aborted",
                                        "executionCount": None,
                                        "error": "Kernel restarted.",
                                    }
                                )
                        except queue.Empty:
                            break
                    km.restart_kernel(now=True)
                    if kc is not None:
                        kc.wait_for_ready(timeout=25)
                    emit({"type": "status", "status": "idle"})
            elif ctype == "shutdown":
                stop_event.set()
                exec_queue.put(None)
                if kc is not None:
                    try:
                        kc.stop_channels()
                    except Exception:
                        pass
                if km is not None:
                    try:
                        km.shutdown_kernel(now=True)
                    except Exception:
                        pass
                emit({"type": "status", "status": "stopped"})
                break
        except Exception as exc:
            emit(
                {
                    "type": "status",
                    "status": "error",
                    "message": f"{exc}\n{traceback.format_exc()}",
                }
            )

    stop_event.set()
    exec_queue.put(None)
    if kc is not None:
        try:
            kc.stop_channels()
        except Exception:
            pass
    if km is not None:
        try:
            km.shutdown_kernel(now=True)
        except Exception:
            pass


if __name__ == "__main__":
    main()
