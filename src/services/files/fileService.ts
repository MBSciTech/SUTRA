import { invoke } from "@tauri-apps/api/core";
import type {
  FileReadResult,
  FileSaveResult,
  LineEnding,
} from "@/services/files/fileTypes";

/**
 * Controlled IPC boundary for native filesystem operations.
 * All disk reads, writes, and OS file dialogs execute inside the Rust backend.
 */
export async function openFileDialog(): Promise<FileReadResult | null> {
  return invoke<FileReadResult | null>("open_file");
}

export async function readFileFromPath(path: string): Promise<FileReadResult> {
  return invoke<FileReadResult>("read_file", { path });
}

export async function saveFileToPath(
  path: string,
  content: string,
  lineEnding: LineEnding,
): Promise<FileSaveResult> {
  return invoke<FileSaveResult>("save_file", { path, content, lineEnding });
}

export async function saveFileAsDialog(
  defaultName: string | undefined,
  content: string,
  lineEnding: LineEnding,
): Promise<FileSaveResult | null> {
  return invoke<FileSaveResult | null>("save_file_as", {
    defaultName,
    content,
    lineEnding,
  });
}
