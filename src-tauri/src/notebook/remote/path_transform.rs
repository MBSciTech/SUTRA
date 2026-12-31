use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonStringToken {
    pub start_byte: usize,
    pub end_byte: usize,
    pub line_number: usize,
    pub value: String,
    pub call_context: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PythonScanResult {
    pub candidates: Vec<PythonStringToken>,
    pub warnings: Vec<String>,
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn parse_string_prefix(src: &[u8], idx: usize) -> Option<(usize, bool, bool, bool)> {
    // Returns (prefix_len, is_raw, is_fstring, is_bytes)
    if idx >= src.len() {
        return None;
    }
    if idx > 0 && is_ident_continue(src[idx - 1]) {
        return None;
    }
    for plen in [2usize, 1usize, 0usize] {
        if idx + plen >= src.len() {
            continue;
        }
        let next = src[idx + plen];
        if next != b'\'' && next != b'"' {
            continue;
        }
        let pref = std::str::from_utf8(&src[idx..idx + plen])
            .ok()?
            .to_ascii_lowercase();
        let valid = matches!(
            pref.as_str(),
            "" | "r" | "u" | "f" | "b" | "fr" | "rf" | "br" | "rb"
        );
        if valid {
            return Some((
                plen,
                pref.contains('r'),
                pref.contains('f'),
                pref.contains('b'),
            ));
        }
    }
    None
}

fn line_number_at(source: &str, byte_offset: usize) -> usize {
    source[..byte_offset]
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        + 1
}

fn extract_preceding_call_name(source: &str, string_start: usize) -> Option<String> {
    let prefix = source[..string_start].trim_end();
    // Handle `open(` or `YOLO(\n  r"..."` or keyword arg `source=`
    let mut scan = prefix;
    if let Some(before_trailing_eq) = scan.strip_suffix('=') {
        let before_eq = before_trailing_eq.trim_end();
        if before_eq.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            // Walk back within the current call expression to '(' without crossing newlines/other calls carelessly
            let window = before_eq
                .rsplit_once('\n')
                .map(|(_, line)| line)
                .unwrap_or(before_eq);
            if let Some(paren_idx) = window.rfind('(') {
                scan = &window[..=paren_idx];
            } else if let Some(paren_idx) = before_eq.rfind('(') {
                scan = &before_eq[..=paren_idx];
            }
        }
    }
    let before_paren = scan.strip_suffix('(')?.trim_end();
    let ident_start = before_paren
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .map(|i| i + 1)
        .unwrap_or(0);
    let name = before_paren[ident_start..].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn unescape_python_string(raw_body: &str, is_raw: bool) -> String {
    if is_raw {
        return raw_body.to_string();
    }
    let mut out = String::with_capacity(raw_body.len());
    let chars: Vec<char> = raw_body.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] != '\\' || i + 1 >= chars.len() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let esc = chars[i + 1];
        match esc {
            '\\' => {
                out.push('\\');
                i += 2;
            }
            '\'' => {
                out.push('\'');
                i += 2;
            }
            '"' => {
                out.push('"');
                i += 2;
            }
            'n' => {
                out.push('\n');
                i += 2;
            }
            'r' => {
                out.push('\r');
                i += 2;
            }
            't' => {
                out.push('\t');
                i += 2;
            }
            'a' => {
                out.push('\x07');
                i += 2;
            }
            'b' => {
                out.push('\x08');
                i += 2;
            }
            'f' => {
                out.push('\x0c');
                i += 2;
            }
            'v' => {
                out.push('\x0b');
                i += 2;
            }
            '0' => {
                out.push('\0');
                i += 2;
            }
            '\n' => {
                i += 2;
            }
            'x' if i + 3 < chars.len() => {
                let hex: String = chars[i + 2..i + 4].iter().collect();
                if let Ok(v) = u8::from_str_radix(&hex, 16) {
                    out.push(v as char);
                    i += 4;
                } else {
                    out.push('\\');
                    i += 1;
                }
            }
            'u' if i + 5 < chars.len() => {
                let hex: String = chars[i + 2..i + 6].iter().collect();
                if let Ok(v) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = char::from_u32(v) {
                        out.push(ch);
                        i += 6;
                        continue;
                    }
                }
                out.push('\\');
                i += 1;
            }
            other => {
                // Unknown Python escape like `\p` in unescaped Windows string literal: preserve `\p`.
                out.push('\\');
                out.push(other);
                i += 2;
            }
        }
    }
    out
}

fn contains_unescaped_fstring_brace(body: &str) -> bool {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                i += 2;
                continue;
            }
            return true;
        }
        i += 1;
    }
    false
}

fn looks_like_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("ws://")
        || lower.starts_with("wss://")
        || lower.starts_with("s3://")
        || lower.starts_with("gs://")
        || lower.starts_with("file://")
        || lower.starts_with("data:")
        || lower.starts_with("mailto:")
}

fn looks_like_regex_literal(value: &str, call_ctx: Option<&str>) -> bool {
    if let Some(ctx) = call_ctx {
        let lower = ctx.to_ascii_lowercase();
        if lower.starts_with("re.") || lower.contains("regex") || lower == "compile" {
            return true;
        }
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Check regex anchors or quantifiers when not starting with Windows drive `X:\`
    let has_drive = is_windows_drive_path(trimmed);
    if trimmed.starts_with('^') || trimmed.ends_with('$') || trimmed.contains("(?") {
        return true;
    }
    if !has_drive
        && (trimmed.contains(r"\d")
            || trimmed.contains(r"\w")
            || trimmed.contains(r"\s")
            || trimmed.contains(r"\b")
            || trimmed.contains(".*")
            || trimmed.contains(".+"))
    {
        return true;
    }
    false
}

pub fn is_windows_drive_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

pub fn is_unc_path(value: &str) -> bool {
    value.starts_with("\\\\") && value.len() > 4 && value[2..].contains('\\')
}

pub fn is_posix_absolute_path(value: &str) -> bool {
    value.starts_with('/') && value.len() > 1 && !value.starts_with("//") && !value.contains('\n')
}

pub fn is_explicit_relative_dot_path(value: &str) -> bool {
    value.starts_with("./")
        || value.starts_with(".\\")
        || value.starts_with("../")
        || value.starts_with("..\\")
}

pub fn is_already_kaggle_remote_path(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed == "/kaggle" || trimmed.starts_with("/kaggle/")
}

fn is_mime_type_or_header(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    matches!(
        lower.split('/').next().unwrap_or(""),
        "text" | "application" | "image" | "video" | "audio" | "font" | "multipart" | "model"
    ) && !lower.contains('.')
        && lower.split('/').count() == 2
}

pub fn is_known_file_extension(value: &str) -> bool {
    let normalized = value.replace('\\', "/");
    let last = normalized.rsplit('/').next().unwrap_or("");
    let Some((_, ext)) = last.rsplit_once('.') else {
        return false;
    };
    if ext.is_empty() || ext.len() > 14 || ext.contains(' ') {
        return false;
    }
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "pt" | "pth"
            | "onnx"
            | "safetensors"
            | "ckpt"
            | "bin"
            | "h5"
            | "keras"
            | "tflite"
            | "joblib"
            | "pkl"
            | "pickle"
            | "mp4"
            | "avi"
            | "mov"
            | "mkv"
            | "webm"
            | "jpg"
            | "jpeg"
            | "png"
            | "bmp"
            | "webp"
            | "tif"
            | "tiff"
            | "wav"
            | "mp3"
            | "flac"
            | "csv"
            | "tsv"
            | "parquet"
            | "feather"
            | "arrow"
            | "json"
            | "jsonl"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "txt"
            | "npy"
            | "npz"
            | "zip"
            | "tar"
            | "gz"
            | "py"
            | "ipynb"
            | "db"
            | "sqlite"
    )
}

pub fn is_file_api_call_context(call_ctx: Option<&str>) -> bool {
    let Some(ctx) = call_ctx else {
        return false;
    };
    let tail = ctx.rsplit('.').next().unwrap_or(ctx).to_ascii_lowercase();
    matches!(
        tail.as_str(),
        "open"
            | "yolo"
            | "path"
            | "purepath"
            | "posixpath"
            | "windowspath"
            | "predict"
            | "train"
            | "val"
            | "export"
            | "read_csv"
            | "read_parquet"
            | "read_json"
            | "read_excel"
            | "imread"
            | "imwrite"
            | "videocapture"
            | "load"
            | "torch_load"
            | "from_pretrained"
            | "listdir"
            | "scandir"
            | "walk"
            | "glob"
            | "rglob"
            | "exists"
            | "isfile"
            | "isdir"
            | "chdir"
            | "load_model"
            | "read_text"
            | "read_bytes"
    )
}

pub fn should_consider_string_as_path_candidate(value: &str, call_ctx: Option<&str>) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 1024
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return false;
    }
    if looks_like_url(trimmed)
        || is_already_kaggle_remote_path(trimmed)
        || is_mime_type_or_header(trimmed)
        || looks_like_regex_literal(trimmed, call_ctx)
    {
        return false;
    }

    if is_windows_drive_path(trimmed)
        || is_unc_path(trimmed)
        || is_explicit_relative_dot_path(trimmed)
        || is_posix_absolute_path(trimmed)
    {
        return true;
    }

    // Plain relative path like "models/potholes/model.pt", "dataset/train", or "weights.pt"
    if (trimmed.contains('/') || trimmed.contains('\\'))
        && !trimmed.starts_with('%')
        && !trimmed.contains('*')
        && !trimmed.contains('?')
    {
        // Reject format/glob-less prose with spaces on both sides unless valid path look
        return !trimmed.contains("://");
    }

    if is_known_file_extension(trimmed) || is_file_api_call_context(call_ctx) {
        return !trimmed.contains('*') && !trimmed.contains(' ');
    }

    false
}

/// Lexically scans Python cell code and extracts string literal path candidates,
/// preserving exact byte spans and 1-based line numbers while flagging unsupported dynamic constructs.
pub fn scan_python_path_candidates(source: &str) -> PythonScanResult {
    let mut candidates = Vec::new();
    let mut warnings = Vec::new();
    let mut seen_warnings: HashSet<String> = HashSet::new();

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut at_line_start = true;

    while i < len {
        let b = bytes[i];

        if b == b'\n' {
            at_line_start = true;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            continue;
        }

        // Skip IPython / Jupyter cell magics (`%%...`), line magics (`%...`), and shell (`!...`)
        if at_line_start && (b == b'%' || b == b'!') {
            let line_end = source[i..].find('\n').map(|off| i + off).unwrap_or(len);
            let magic_line = source[i..line_end].trim();
            if magic_line.contains('\\') || magic_line.contains(":/") || magic_line.starts_with('!')
            {
                let msg = format!(
                    "Notebook magic or shell command at line {} is executed as-is without rewriting local paths: {}",
                    line_number_at(source, i),
                    magic_line.chars().take(80).collect::<String>()
                );
                if seen_warnings.insert(msg.clone()) {
                    warnings.push(msg);
                }
            }
            i = line_end;
            continue;
        }
        at_line_start = false;

        // Skip Python comments `# ...`
        if b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if let Some((plen, is_raw, is_fstring, is_bytes)) = parse_string_prefix(bytes, i) {
            let quote_start = i + plen;
            let quote_byte = bytes[quote_start];
            let is_triple = quote_start + 2 < len
                && bytes[quote_start + 1] == quote_byte
                && bytes[quote_start + 2] == quote_byte;
            let delim_len = if is_triple { 3 } else { 1 };
            let body_start = quote_start + delim_len;
            let mut j = body_start;

            while j < len {
                if bytes[j] == b'\\' && j + 1 < len {
                    j += 2;
                    continue;
                }
                if is_triple {
                    if j + 2 < len
                        && bytes[j] == quote_byte
                        && bytes[j + 1] == quote_byte
                        && bytes[j + 2] == quote_byte
                    {
                        break;
                    }
                    j += 1;
                } else {
                    if bytes[j] == b'\n' {
                        // Unterminated single-line literal (e.g. syntax error) — abort string safely
                        j = len;
                        break;
                    }
                    if bytes[j] == quote_byte {
                        break;
                    }
                    j += 1;
                }
            }

            if j >= len || (is_triple && j + 2 >= len) {
                // Syntax error / unterminated string literal: leave code untouched and move safely past start
                let msg = format!(
                    "Unterminated string literal near line {}; transparent path translation skipped that fragment.",
                    line_number_at(source, i)
                );
                if seen_warnings.insert(msg.clone()) {
                    warnings.push(msg);
                }
                i = body_start;
                continue;
            }

            let body_end = j;
            let token_end = body_end + delim_len;
            let raw_body = &source[body_start..body_end];
            let line_num = line_number_at(source, i);
            let call_ctx = extract_preceding_call_name(source, i);

            if !is_bytes {
                if is_fstring && contains_unescaped_fstring_brace(raw_body) {
                    if raw_body.contains(":/")
                        || raw_body.contains(":\\")
                        || raw_body.contains('/')
                        || raw_body.contains('\\')
                    {
                        let msg = format!(
                            "Dynamic f-string path expression at line {} cannot be statically translated before remote execution; consider assigning a static root variable or path string.",
                            line_num
                        );
                        if seen_warnings.insert(msg.clone()) {
                            warnings.push(msg);
                        }
                    }
                } else {
                    let unescaped = unescape_python_string(raw_body, is_raw);
                    if should_consider_string_as_path_candidate(&unescaped, call_ctx.as_deref()) {
                        candidates.push(PythonStringToken {
                            start_byte: i,
                            end_byte: token_end,
                            line_number: line_num,
                            value: unescaped,
                            call_context: call_ctx,
                        });
                    }
                }
            }

            i = token_end;
            continue;
        }

        // Advance cleanly over multi-byte UTF-8 chars outside strings
        if let Some(ch) = source[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }

    PythonScanResult {
        candidates,
        warnings,
    }
}

pub fn format_python_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Replaces only validated non-overlapping Python string literal spans with their remote equivalents,
/// preserving exact surrounding code, comments, formatting, and line numbers.
pub fn rewrite_python_literals(
    source: &str,
    mut replacements: Vec<(usize, usize, String)>,
) -> String {
    if replacements.is_empty() {
        return source.to_string();
    }
    replacements.sort_by_key(|(start, _, _)| *start);

    let mut out = String::with_capacity(source.len() + 64);
    let mut cursor = 0usize;
    for (start, end, remote_path) in replacements {
        if start < cursor || end > source.len() || start >= end {
            continue;
        }
        out.push_str(&source[cursor..start]);
        out.push_str(&format_python_string_literal(&remote_path));
        cursor = end;
    }
    out.push_str(&source[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_raw_normal_escaped_and_multi_paths_preserving_lines_and_ignoring_non_paths() {
        let code = r#"
# Comment mentioning r"C:\ignored\comment.pt"
import re
from pathlib import Path
from ultralytics import YOLO

url = "https://example.com/models/model.pt"
pattern = re.compile(r"C:\regex\d+\.pt")
regex2 = r"^\d+\s+items$"
label = "pothole detection"
mime = "image/png"

model = YOLO(
    r"C:\Users\MaharshiJB\RDD\models\potholes\pothole_detection_v1.pt"
)
weights = "C:\\project\\models\\model.pt"
p = Path("C:/project/data/input.csv")
rel = "models/potholes/model.pt"
results = model.predict(
    r"C:\Users\MaharshiJB\RDD\inputs\WithGPX\road_73\road_footage_73.mp4",
    conf=0.25
)
"#;

        let scan = scan_python_path_candidates(code);
        let vals: Vec<&str> = scan.candidates.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(
            vals,
            vec![
                r"C:\Users\MaharshiJB\RDD\models\potholes\pothole_detection_v1.pt",
                r"C:\project\models\model.pt",
                "C:/project/data/input.csv",
                "models/potholes/model.pt",
                r"C:\Users\MaharshiJB\RDD\inputs\WithGPX\road_73\road_footage_73.mp4",
            ]
        );

        let replacements = vec![
            (
                scan.candidates[0].start_byte,
                scan.candidates[0].end_byte,
                "/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt"
                    .to_string(),
            ),
            (
                scan.candidates[4].start_byte,
                scan.candidates[4].end_byte,
                "/kaggle/working/sutra-project/RDD/inputs/WithGPX/road_73/road_footage_73.mp4"
                    .to_string(),
            ),
        ];
        let rewritten = rewrite_python_literals(code, replacements);
        assert_eq!(code.lines().count(), rewritten.lines().count());
        assert!(rewritten.contains("https://example.com/models/model.pt"));
        assert!(rewritten.contains(r#"pattern = re.compile(r"C:\regex\d+\.pt")"#));
        assert!(rewritten.contains(r#"# Comment mentioning r"C:\ignored\comment.pt""#));
        assert!(rewritten.contains(
            r#""/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt""#
        ));
    }

    #[test]
    fn flags_dynamic_fstrings_syntax_errors_and_magics_cleanly() {
        let code = r#"%cd C:\project
!ls C:\project
dyn = f"C:\Users\{user}\model.pt"
broken = "C:\unterminated
x = open("ok/config.json")
"#;
        let scan = scan_python_path_candidates(code);
        assert!(scan.warnings.iter().any(|w| w.contains("magic or shell")));
        assert!(scan.warnings.iter().any(|w| w.contains("Dynamic f-string")));
        assert!(scan
            .warnings
            .iter()
            .any(|w| w.contains("Unterminated string")));
    }

    #[test]
    fn recognizes_posix_paths_directory_apis_and_preserves_multiline_offsets() {
        let code = r#"
from pathlib import Path
import os

files = os.listdir(r"C:\project\images")
jpgs = Path("/mnt/data/dataset").glob("*.jpg")
weights = "C:\\project\\models\\best.pt"
model = YOLO(weights)
"#;
        let scan = scan_python_path_candidates(code);
        let vals: Vec<&str> = scan.candidates.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(
            vals,
            vec![
                r"C:\project\images",
                "/mnt/data/dataset",
                r"C:\project\models\best.pt",
            ]
        );
    }
}
