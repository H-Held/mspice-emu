// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Licence hygiene check of the mspice-emu repository: no binaries, no large
//! files, no vendor SDKs, no forbidden licence markers, SPDX headers per
//! folder, simavr (GPL-3.0) separated, downloads only through `fetch.sh`.
//! Standard library only.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest allowed file in bytes (HYG002).
pub const MAX_FILE_BYTES: u64 = 1_048_576;

/// Bytes read to look for a NUL byte (HYG001).
const SNIFF_BYTES: usize = 8192;

/// Binary, archive and FPGA vendor formats (HYG001). The last 8 are FPGA
/// vendor binary or encrypted formats; list to verify.
const BINARY_EXTENSIONS: [&str; 29] = [
    "bin", "rom", "elf", "hex", "a", "o", "obj", "lib", "dll", "so", "dylib", "exe", "img", "fw",
    "zip", "tar", "gz", "xz", "bz2", "7z", "jar", "dcp", "xci", "ngc", "bit", "sof", "pof", "qxp",
    "vp",
];

/// Source files that need an SPDX header (HYG005).
const SOURCE_EXTENSIONS: [&str; 12] = [
    "rs", "c", "h", "cpp", "hpp", "py", "sh", "ps1", "v", "sv", "repl", "cs",
];

/// Vendor SDK directory names (HYG004), compared case-insensitively.
const VENDOR_DIRS: [&str; 5] = ["esp-idf", "cmsis", "avr-libc", "unisims", "altera_mf"];

/// Top-level directories that are not checked.
const SKIPPED_TOP_DIRS: [&str; 2] = ["target", "downloads"];

const MARKERS_FILE: &str = "tools/hygiene/markers.txt";
const ALLOW_FILE: &str = ".hygiene-allow";
const THIRD_PARTY_FILE: &str = "THIRD_PARTY.md";
const EXTERNAL_HEADING: &str = "External programs";
const EXTERNAL_COLUMNS: [&str; 5] = ["Program", "Version", "Licence", "Used as", "Obtained by"];

// Patterns are split, so this file does not match its own rules.
const SIMAVR_INCLUDES: [&str; 2] = [
    concat!("#include \"", "sim_"),
    concat!("#include <", "simavr/"),
];
const QEMU_INCLUDES: [&str; 2] = [
    concat!("#include \"", "hw/"),
    concat!("#include \"", "qemu/"),
];
const DOWNLOAD_WORDS: [&str; 3] = [
    concat!("cu", "rl"),
    concat!("wg", "et"),
    concat!("Invoke-", "WebRequest"),
];
const SPDX_TAG: &str = concat!("SPDX-License-", "Identifier:");

/// One finding: `error <code>: <location>: <text>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    /// Path relative to the checked directory, with `/`.
    pub path: String,
    pub line: Option<usize>,
    pub text: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(
                f,
                "error {}: {}:{line}: {}",
                self.code, self.path, self.text
            ),
            None => write!(f, "error {}: {}: {}", self.code, self.path, self.text),
        }
    }
}

/// Usage errors (`HYG000`, exit code 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error HYG000: {}", self.0)
    }
}

/// Result of a check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Files checked, symlinks included.
    pub files: usize,
    /// Sorted by path, then in line order within a file.
    pub findings: Vec<Finding>,
}

/// Checks the directory `dir`.
pub fn check(dir: &Path) -> Result<Report, UsageError> {
    if !dir.is_dir() {
        return Err(UsageError(format!(
            "directory '{}' not found",
            dir.display()
        )));
    }
    let allowed = read_allow_file(dir)?;
    let markers = markers();
    let mut files = Vec::new();
    collect(dir, dir, &mut files);
    let mut per_file: BTreeMap<String, Vec<Finding>> = BTreeMap::new();
    for (rel, path) in &files {
        let findings = check_file(rel, path, allowed.contains(rel.as_str()), &markers);
        if !findings.is_empty() {
            per_file.entry(rel.clone()).or_default().extend(findings);
        }
    }
    let third_party = dir.join(THIRD_PARTY_FILE);
    if third_party.is_file() {
        let findings = check_third_party(&third_party);
        if !findings.is_empty() {
            per_file
                .entry(THIRD_PARTY_FILE.to_string())
                .or_default()
                .extend(findings);
        }
    }
    Ok(Report {
        files: files.len(),
        findings: per_file.into_values().flatten().collect(),
    })
}

/// Markers from `markers.txt`, built into the program.
fn markers() -> Vec<String> {
    include_str!("../markers.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Paths allowed by `.hygiene-allow` (HYG001 and HYG002 only).
fn read_allow_file(dir: &Path) -> Result<std::collections::BTreeSet<String>, UsageError> {
    let mut allowed = std::collections::BTreeSet::new();
    let Ok(bytes) = fs::read(dir.join(ALLOW_FILE)) else {
        return Ok(allowed);
    };
    for (index, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split_once(char::is_whitespace) {
            Some((path, reason)) if !reason.trim().is_empty() => {
                allowed.insert(path.to_string());
            }
            _ => {
                return Err(UsageError(format!(
                    "{ALLOW_FILE}:{}: entry needs a path and a reason",
                    index + 1
                )));
            }
        }
    }
    Ok(allowed)
}

/// All files below `dir`, as (relative path with `/`, full path). Does not
/// follow symlinks. Skips `.git` everywhere and `target/`, `downloads/` at the
/// top.
fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let rel = relative(root, &path);
        let name = entry.file_name();
        if meta.is_dir() {
            let top = dir == root;
            if name == ".git" || (top && SKIPPED_TOP_DIRS.iter().any(|skip| name == *skip)) {
                continue;
            }
            collect(root, &path, out);
        } else {
            out.push((rel, path));
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn extension(rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, ext)| ext.to_ascii_lowercase())
}

fn finding(code: &'static str, rel: &str, line: Option<usize>, text: String) -> Finding {
    Finding {
        code,
        path: rel.to_string(),
        line,
        text,
    }
}

fn check_file(rel: &str, path: &Path, allowed: bool, markers: &[String]) -> Vec<Finding> {
    let mut out = Vec::new();
    let ext = extension(rel);
    let meta = fs::symlink_metadata(path).ok();
    let is_symlink = meta.as_ref().is_some_and(fs::Metadata::is_symlink);
    let size = meta.as_ref().map_or(0, fs::Metadata::len);

    let binary_ext = ext.as_deref().filter(|ext| BINARY_EXTENSIONS.contains(ext));
    if let Some(ext) = binary_ext
        && !allowed
    {
        out.push(finding(
            "HYG001",
            rel,
            None,
            format!(
                "binary or archive file type '.{ext}' is not allowed; download it with scripts/fetch.sh instead"
            ),
        ));
    }
    // Vendor SDK directory: directory components only, the first match.
    let dirs: Vec<&str> = rel.split('/').collect();
    if let Some(name) = dirs[..dirs.len().saturating_sub(1)]
        .iter()
        .find(|name| is_vendor_dir(name))
    {
        out.push(finding(
            "HYG004",
            rel,
            None,
            format!(
                "vendor SDK directory '{name}' is not allowed; build against a downloaded copy"
            ),
        ));
    }
    if is_symlink {
        return out;
    }
    if size > MAX_FILE_BYTES && !allowed {
        out.push(finding(
            "HYG002",
            rel,
            None,
            format!("file is {size} bytes, limit is {MAX_FILE_BYTES}"),
        ));
    }
    let head = read_head(path);
    let has_nul = head.contains(&0);
    if has_nul && binary_ext.is_none() && !allowed {
        out.push(finding(
            "HYG001",
            rel,
            None,
            "binary content (NUL byte) is not allowed; download it with scripts/fetch.sh instead"
                .to_string(),
        ));
    }
    if has_nul || binary_ext.is_some() || size > MAX_FILE_BYTES {
        return out;
    }
    let Ok(bytes) = fs::read(path) else {
        return out;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut line_findings = check_text(rel, ext.as_deref(), &text, markers);
    line_findings.sort_by_key(|finding| finding.line);
    out.extend(line_findings);
    out
}

fn is_vendor_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    VENDOR_DIRS.contains(&lower.as_str())
        || lower.starts_with("stm32cube")
        || lower.ends_with("_hal_driver")
}

fn read_head(path: &Path) -> Vec<u8> {
    let mut head = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(SNIFF_BYTES as u64).read_to_end(&mut head);
    }
    head
}

/// Line checks of a text file: HYG003, HYG005, HYG006, HYG008.
fn check_text(rel: &str, ext: Option<&str>, text: &str, markers: &[String]) -> Vec<Finding> {
    let mut out = Vec::new();
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let docs = ext == Some("md") || name.starts_with("LICENSE");
    let top = rel.split('/').next().unwrap_or("");
    let in_simavr = top == "simavr" && rel.contains('/');
    let lower_markers: Vec<String> = markers.iter().map(|m| m.to_lowercase()).collect();

    for (index, line) in text.lines().enumerate() {
        let number = Some(index + 1);
        if !docs && rel != MARKERS_FILE {
            let lower = line.to_lowercase();
            for (marker, lower_marker) in markers.iter().zip(&lower_markers) {
                if lower.contains(lower_marker.as_str()) {
                    out.push(finding(
                        "HYG003",
                        rel,
                        number,
                        format!("forbidden licence marker '{marker}'"),
                    ));
                }
            }
        }
        if !docs {
            if in_simavr {
                if QEMU_INCLUDES.iter().any(|pattern| line.contains(pattern)) {
                    out.push(finding(
                        "HYG006",
                        rel,
                        number,
                        "simavr/ must not use QEMU code".to_string(),
                    ));
                }
            } else if SIMAVR_INCLUDES.iter().any(|pattern| line.contains(pattern))
                || (name == "Cargo.toml" && is_simavr_dependency(line))
            {
                out.push(finding(
                    "HYG006",
                    rel,
                    number,
                    "simavr (GPL-3.0) code must stay in simavr/".to_string(),
                ));
            }
        }
        if top == "scripts" && !name.starts_with("fetch.") && has_download_word(line) {
            out.push(finding(
                "HYG008",
                rel,
                number,
                "direct download; use scripts/fetch.sh with a pinned SHA-256".to_string(),
            ));
        }
    }
    if ext.is_some_and(|ext| SOURCE_EXTENSIONS.contains(&ext)) {
        out.extend(check_spdx(rel, top, text));
    }
    out
}

fn is_simavr_dependency(line: &str) -> bool {
    let line = line.trim();
    let key = line
        .strip_prefix('[')
        .and_then(|section| section.strip_suffix(']'))
        .and_then(|section| section.rsplit_once('.'))
        .map_or_else(
            || line.split(['=', '.']).next().unwrap_or("").trim(),
            |(_, last)| last.trim(),
        );
    let key = key.trim_matches('"');
    key == "simavr" || key.starts_with("simavr-") || key.starts_with("simavr_")
}

fn has_download_word(line: &str) -> bool {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .any(|word| DOWNLOAD_WORDS.iter().any(|w| word.eq_ignore_ascii_case(w)))
}

/// HYG005: SPDX header in the first 10 lines, allowed value per folder.
fn check_spdx(rel: &str, top: &str, text: &str) -> Option<Finding> {
    let in_folder = rel.contains('/');
    let expected: &[&str] = match top {
        "simavr" if in_folder => &["GPL-3.0-or-later"],
        "qemu" if in_folder => &["GPL-2.0-or-later", "GPL-2.0-only"],
        _ => &["GPL-2.0-or-later"],
    };
    let found = text.lines().take(10).find_map(|line| {
        line.split_once(SPDX_TAG).map(|(_, value)| {
            value
                .trim()
                .trim_end_matches("*/")
                .trim_end_matches("-->")
                .trim()
                .to_string()
        })
    });
    match found {
        None => Some(finding(
            "HYG005",
            rel,
            None,
            "missing SPDX-License-Identifier in first 10 lines".to_string(),
        )),
        Some(found) if expected.contains(&found.as_str()) => None,
        Some(found) => Some(finding(
            "HYG005",
            rel,
            None,
            format!(
                "licence '{found}' not allowed in this folder, expected '{}'",
                expected.join("' or '")
            ),
        )),
    }
}

/// HYG007 and HYG009: table of external programs in `THIRD_PARTY.md`.
fn check_third_party(path: &Path) -> Vec<Finding> {
    let text = fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|line| line.starts_with('#') && line.contains(EXTERNAL_HEADING));
    let header = heading.and_then(|start| {
        lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .take_while(|(_, line)| !line.starts_with('#'))
            .find(|(_, line)| cells(line) == EXTERNAL_COLUMNS)
            .map(|(index, _)| index)
    });
    let Some(header) = header else {
        return vec![Finding {
            code: "HYG007",
            path: THIRD_PARTY_FILE.to_string(),
            line: None,
            text: format!("table '{EXTERNAL_HEADING}' not found"),
        }];
    };
    let mut out = Vec::new();
    // Rows follow the separator line after the header.
    for (index, line) in lines.iter().enumerate().skip(header + 2) {
        if !line.trim_start().starts_with('|') {
            break;
        }
        let row = cells(line);
        for (column, name) in EXTERNAL_COLUMNS.iter().enumerate() {
            if row.get(column).is_none_or(|cell| cell.is_empty()) {
                out.push(Finding {
                    code: "HYG009",
                    path: THIRD_PARTY_FILE.to_string(),
                    line: Some(index + 1),
                    text: format!("external program row has empty column '{name}'"),
                });
            }
        }
    }
    out
}

/// Cells of a Markdown table row, trimmed.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let inner = line
        .strip_prefix('|')
        .and_then(|rest| rest.strip_suffix('|'))
        .unwrap_or(line);
    inner
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}
