// SPDX-License-Identifier: MIT

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 256 * 1024;
const APP_COMMAND: &str = "cosmic-translate-applet";

fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom"))
}

fn backup_path(key: char) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join(format!("cosmic-translate-applet/ctrl-shift-{key}-key")))
}

fn read_file(path: &Path) -> io::Result<Option<String>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };

    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("拒绝读取非普通文件：{}", path.display()),
        ));
    }

    if meta.len() > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "快捷键文件超过 256 KiB",
        ));
    }

    fs::read_to_string(path).map(Some)
}

fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "文件路径没有父目录")
    })?;

    fs::create_dir_all(parent)?;

    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "拒绝覆盖符号链接",
            ));
        }
    }

    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{name}.{}.tmp", std::process::id()));

    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;

        file.write_all(contents)?;
        file.sync_all()?;
        fs::rename(&temp, path)?;

        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }

    result
}

fn split_top(text: &str, separator: u8) -> Option<Vec<&str>> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.checked_sub(1)?,
            b if b == separator && depth == 0 => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }

    if depth != 0 {
        return None;
    }

    parts.push(&text[start..]);
    Some(parts)
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut escaped = false;

    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }

    out
}

fn split_entries(text: &str) -> Option<Vec<(String, String)>> {
    let clean = strip_comments(text);
    let inner = clean.trim().strip_prefix('{')?.strip_suffix('}')?;

    split_top(inner, b',')?
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .map(|entry| {
            let fields = split_top(entry, b':')?;
            match fields.as_slice() {
                [key, value] if !key.trim().is_empty() && !value.trim().is_empty() => {
                    Some((key.trim().to_string(), value.trim().to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

fn emit(entries: &[(String, String)]) -> String {
    if entries.is_empty() {
        return "{}\n".to_string();
    }

    let mut out = String::from("{\n");
    for (key, value) in entries {
        out.push_str(&format!("    {key}: {value},\n"));
    }
    out.push_str("}\n");
    out
}

fn binding_matches(key: &str, expected: &[&str], expected_key: &str) -> bool {
    let Some(inner) = key.trim().strip_prefix('(').and_then(|s| s.strip_suffix(')')) else {
        return false;
    };

    let Some(fields) = split_top(inner, b',') else {
        return false;
    };

    let mut modifiers = None;
    let mut pressed_key = None;

    for field in fields {
        let Some((name, value)) = field.split_once(':') else {
            continue;
        };

        let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();

        match name.trim() {
            "modifiers" => {
                let Some(inner) = value.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                    return false;
                };
                let mut items: Vec<String> = inner
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                items.sort();
                modifiers = Some(items);
            }
            "key" => {
                pressed_key = Some(value.trim_matches('"').to_ascii_lowercase());
            }
            _ => {}
        }
    }

    let mut expected: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    expected.sort();

    modifiers == Some(expected)
        && pressed_key.as_deref() == Some(&expected_key.to_ascii_lowercase())
}

fn is_ours(value: &str) -> bool {
    let Some(inner) = value
        .trim()
        .strip_prefix("Spawn(")
        .and_then(|s| s.strip_suffix(')'))
    else {
        return false;
    };

    let Some(command) = inner.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return false;
    };

    command.ends_with(&format!("{APP_COMMAND} --translate-selection"))
        || command.ends_with(&format!("{APP_COMMAND} --translate-window"))
}

fn register_binding(
    path: &Path,
    backup: &Path,
    executable: &Path,
    key: &str,
    argument: &str,
) -> Result<(), String> {
    let command = format!(
        "Spawn({:?})",
        format!("{} {argument}", executable.display())
    );

    for _ in 0..3 {
        let existing = read_file(path).map_err(|e| e.to_string())?;
        let previous_backup = read_file(backup).map_err(|e| e.to_string())?;

        let mut entries = match existing.as_deref() {
            Some(text) if !text.trim().is_empty() => {
                split_entries(text).ok_or("无法解析 COSMIC 快捷键配置，未作修改")?
            }
            _ => Vec::new(),
        };

        let target_indices: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, (binding, _))| {
                binding_matches(binding, &["Ctrl", "Shift"], key)
            })
            .map(|(i, _)| i)
            .collect();

        let mut aside = None;

        if let Some(&index) = target_indices.first() {
            if entries[index].1 == command {
                // 已经注册，不重复写入。
            } else {
                let old = emit(
                    &target_indices
                        .iter()
                        .map(|&i| entries[i].clone())
                        .collect::<Vec<_>>(),
                );

                match previous_backup.as_deref() {
                    None => aside = Some(old),
                    Some(saved) if saved == old => {}
                    Some(_) => {
                        return Err(format!(
                            "Ctrl+Shift+{key} 已被其他程序重新占用，原绑定备份不一致；未覆盖。"
                        ));
                    }
                }

                entries.retain(|(binding, _)| {
                    !binding_matches(binding, &["Ctrl", "Shift"], key)
                });
                entries.push((
                    format!("(modifiers: [Ctrl, Shift], key: \"{key}\")"),
                    command.clone(),
                ));
            }
        } else {
            entries.push((
                format!("(modifiers: [Ctrl, Shift], key: \"{key}\")"),
                command.clone(),
            ));
        }

        let updated = emit(&entries);

        if read_file(path).map_err(|e| e.to_string())? != existing {
            continue;
        }

        if let Some(saved) = aside {
            write_atomic(backup, saved.as_bytes()).map_err(|e| e.to_string())?;
        }

        if existing.as_deref() != Some(updated.as_str()) {
            write_atomic(path, updated.as_bytes()).map_err(|e| e.to_string())?;
        }

        return Ok(());
    }

    Err(format!("Ctrl+Shift+{key} 注册时配置连续变化，请稍后重试。"))
}

fn set_default() -> Result<(), String> {
    let path = config_path().ok_or("无法确定 COSMIC 配置目录")?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;

    // 清理之前误添加的 Super+Shift+T 绑定。
    if let Some(existing) = read_file(&path).map_err(|e| e.to_string())? {
        if !existing.trim().is_empty() {
            let mut entries =
                split_entries(&existing).ok_or("无法解析 COSMIC 快捷键配置，未作修改")?;
            let original_len = entries.len();

            entries.retain(|(binding, value)| {
                !(binding_matches(binding, &["Super", "Shift"], "t") && is_ours(value))
            });

            if entries.len() != original_len {
                write_atomic(&path, emit(&entries).as_bytes())
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    let backup_t = backup_path('t').ok_or("无法确定 T 快捷键备份目录")?;
    let backup_e = backup_path('e').ok_or("无法确定 E 快捷键备份目录")?;

    register_binding(&path, &backup_t, &executable, "t", "--translate-selection")?;
    register_binding(&path, &backup_e, &executable, "e", "--translate-window")?;

    Ok(())
}

pub fn register() {
    if let Err(error) = set_default() {
        eprintln!("COSMIC Translate 快捷键注册失败：{error}");
    }
}
