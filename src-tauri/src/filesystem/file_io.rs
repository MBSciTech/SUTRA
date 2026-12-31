use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Payload returned to the frontend when reading a text file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReadResult {
    pub path: String,
    pub name: String,
    pub content: String,
    pub encoding: String,
    pub line_ending: String,
}

/// Payload returned to the frontend after saving a text file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSaveResult {
    pub path: String,
    pub name: String,
    pub line_ending: String,
}

fn validate_non_empty_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("File path must not be empty.".to_string());
    }
    Ok(PathBuf::from(trimmed))
}

fn extract_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("untitled")
        .to_string()
}

fn detect_line_ending(raw_text: &str) -> &'static str {
    if raw_text.contains("\r\n") {
        "CRLF"
    } else {
        "LF"
    }
}

fn normalize_line_ending_choice(choice: Option<&str>) -> &'static str {
    match choice {
        Some("CRLF") | Some("crlf") => "CRLF",
        _ => "LF",
    }
}

fn prepare_content_for_disk(content: &str, line_ending: &str) -> String {
    let normalized = content.replace("\r\n", "\n");
    if line_ending == "CRLF" {
        normalized.replace('\n', "\r\n")
    } else {
        normalized
    }
}

/// Validates and reads a UTF-8 text file from disk.
pub fn read_text_file(raw_path: &str) -> Result<FileReadResult, String> {
    let path = validate_non_empty_path(raw_path)?;

    if !path.exists() {
        return Err(format!("File not found: {}", path.display()));
    }
    if path.is_dir() {
        return Err(format!(
            "Cannot open directory as a file: {}",
            path.display()
        ));
    }

    let bytes =
        fs::read(&path).map_err(|err| format!("Failed to read '{}': {err}", path.display()))?;

    if bytes.contains(&0) {
        return Err(format!(
            "Cannot open binary file '{}': SUTRA currently supports UTF-8 text files.",
            path.display()
        ));
    }

    let raw_text = String::from_utf8(bytes).map_err(|_| {
        format!(
            "File '{}' is not valid UTF-8 text and cannot be opened safely.",
            path.display()
        )
    })?;

    let line_ending = detect_line_ending(&raw_text).to_string();
    let content = raw_text.replace("\r\n", "\n");
    let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    // Avoid Windows verbatim `\\?\` prefix leaking into UI display paths.
    let display_path = strip_windows_verbatim_prefix(canonical);

    Ok(FileReadResult {
        name: extract_file_name(&display_path),
        path: display_path.to_string_lossy().into_owned(),
        content,
        encoding: "UTF-8".to_string(),
        line_ending,
    })
}

/// Validates and writes a UTF-8 text file safely to disk.
pub fn write_text_file(
    raw_path: &str,
    content: &str,
    line_ending: Option<&str>,
) -> Result<FileSaveResult, String> {
    let path = validate_non_empty_path(raw_path)?;

    if path.is_dir() {
        return Err(format!(
            "Cannot write to directory path: {}",
            path.display()
        ));
    }

    let parent = path.parent().ok_or_else(|| {
        format!(
            "Invalid target path '{}': missing parent directory.",
            path.display()
        )
    })?;

    if !parent.as_os_str().is_empty() && !parent.exists() {
        return Err(format!(
            "Parent directory does not exist for '{}'.",
            path.display()
        ));
    }

    let resolved_ending = normalize_line_ending_choice(line_ending);
    let encoded = prepare_content_for_disk(content, resolved_ending);

    write_atomically(&path, encoded.as_bytes())
        .map_err(|err| format!("Failed to save '{}': {err}", path.display()))?;

    let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    let display_path = strip_windows_verbatim_prefix(canonical);

    Ok(FileSaveResult {
        name: extract_file_name(&display_path),
        path: display_path.to_string_lossy().into_owned(),
        line_ending: resolved_ending.to_string(),
    })
}

fn write_atomically(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = extract_file_name(target);
    let tmp_name = format!(".sutra-tmp-{}-{file_name}", std::process::id());
    let tmp_path = parent.join(tmp_name);

    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

#[cfg(windows)]
pub fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

#[cfg(not(windows))]
pub fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn create_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-test-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn write_and_read_round_trip_lf() {
        let dir = create_temp_dir("roundtrip-lf");
        let file_path = dir.join("sample.rs");
        let path_str = file_path.to_string_lossy().into_owned();

        let save_res = write_text_file(
            &path_str,
            "fn main() {\n    println!(\"hi\");\n}\n",
            Some("LF"),
        )
        .expect("write should succeed");
        assert_eq!(save_res.name, "sample.rs");
        assert_eq!(save_res.line_ending, "LF");

        let read_res = read_text_file(&path_str).expect("read should succeed");
        assert_eq!(read_res.content, "fn main() {\n    println!(\"hi\");\n}\n");
        assert_eq!(read_res.line_ending, "LF");
        assert_eq!(read_res.encoding, "UTF-8");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_and_read_preserves_crlf() {
        let dir = create_temp_dir("roundtrip-crlf");
        let file_path = dir.join("win.txt");
        let path_str = file_path.to_string_lossy().into_owned();

        write_text_file(&path_str, "line1\nline2", Some("CRLF")).expect("write CRLF");
        let raw = fs::read_to_string(&file_path).expect("raw read");
        assert_eq!(raw, "line1\r\nline2");

        let read_res = read_text_file(&path_str).expect("read CRLF");
        assert_eq!(read_res.line_ending, "CRLF");
        assert_eq!(read_res.content, "line1\nline2");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_missing_empty_and_directory_paths() {
        assert!(read_text_file("   ").is_err());
        assert!(read_text_file("/definitely/missing/sutra_file_12345.txt").is_err());

        let dir = create_temp_dir("dir-reject");
        let dir_str = dir.to_string_lossy().into_owned();
        assert!(read_text_file(&dir_str).is_err());
        assert!(write_text_file(&dir_str, "abc", None).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_binary_file() {
        let dir = create_temp_dir("binary-reject");
        let file_path = dir.join("bin.dat");
        fs::write(&file_path, [0x00, 0x01, 0x02]).expect("write bytes");

        let err = read_text_file(&file_path.to_string_lossy()).expect_err("binary rejected");
        assert!(err.contains("binary"));

        let _ = fs::remove_dir_all(&dir);
    }
}
