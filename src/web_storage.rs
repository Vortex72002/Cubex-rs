use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use std::collections::BTreeSet;
use std::path::Path;

const FILE_PREFIX: &str = "cubex_vfs:f:";
const DIR_PREFIX: &str = "cubex_vfs:d:";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn norm_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = raw
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() {
        "/".into()
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn file_key(norm: &str) -> String {
    format!("{FILE_PREFIX}{norm}")
}

fn dir_key(norm: &str) -> String {
    format!("{DIR_PREFIX}{norm}")
}

pub fn write_str(path: &Path, contents: &str) -> anyhow::Result<()> {
    let Some(st) = storage() else {
        anyhow::bail!("Browser localStorage unavailable");
    };
    let norm = norm_path(path);
    if let Some(pos) = norm.rfind('/') {
        if pos > 0 {
            let _ = st.set_item(&dir_key(&norm[..pos]), "1");
        }
    }
    st.set_item(&file_key(&norm), contents)
        .map_err(|e| anyhow::anyhow!("localStorage set_item failed: {e:?}"))
}

pub fn read_str(path: &Path) -> Option<String> {
    let st = storage()?;
    let norm = norm_path(path);
    st.get_item(&file_key(&norm)).ok().flatten()
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let encoded = B64.encode(bytes);
    write_str(path, &format!("b64:{encoded}"))
}

pub fn read_bytes(path: &Path) -> anyhow::Result<Vec<u8>> {
    let raw = read_str(path)
        .ok_or_else(|| anyhow::anyhow!("Missing virtual file {}", path.display()))?;
    let payload = raw.strip_prefix("b64:").unwrap_or(&raw);
    Ok(B64.decode(payload)?)
}

pub fn mkdir_all(path: &Path) -> anyhow::Result<()> {
    let Some(st) = storage() else {
        return Ok(());
    };
    let norm = norm_path(path);
    let _ = st.set_item(&dir_key(&norm), "1");
    Ok(())
}

pub fn create_dir_exclusive(path: &Path) -> std::io::Result<()> {
    if is_dir(path) || exists(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "directory already exists",
        ));
    }
    let _ = mkdir_all(path);
    Ok(())
}

pub fn exists(path: &Path) -> bool {
    let Some(st) = storage() else {
        return false;
    };
    let norm = norm_path(path);
    if st.get_item(&file_key(&norm)).ok().flatten().is_some() {
        return true;
    }
    is_dir(path)
}

pub fn is_dir(path: &Path) -> bool {
    let Some(st) = storage() else {
        return false;
    };
    let norm = norm_path(path);
    if norm == "/" {
        return true;
    }
    if st.get_item(&dir_key(&norm)).ok().flatten().is_some() {
        return true;
    }
    let f_prefix = format!("{}{}/", FILE_PREFIX, norm);
    let d_prefix = format!("{}{}/", DIR_PREFIX, norm);
    let len = st.length().unwrap_or(0);
    for i in 0..len {
        if let Ok(Some(k)) = st.key(i) {
            if k.starts_with(&f_prefix) || k.starts_with(&d_prefix) {
                return true;
            }
        }
    }
    false
}

pub fn list_subdir_names(parent: &Path) -> Vec<String> {
    let Some(st) = storage() else {
        return Vec::new();
    };
    let p_norm = norm_path(parent);
    let f_prefix = if p_norm == "/" {
        format!("{FILE_PREFIX}/")
    } else {
        format!("{FILE_PREFIX}{p_norm}/")
    };
    let d_prefix = if p_norm == "/" {
        format!("{DIR_PREFIX}/")
    } else {
        format!("{DIR_PREFIX}{p_norm}/")
    };

    let mut out = BTreeSet::new();
    let len = st.length().unwrap_or(0);
    for i in 0..len {
        if let Ok(Some(k)) = st.key(i) {
            if let Some(rest) = k.strip_prefix(&d_prefix) {
                if let Some(child) = rest.split('/').next() {
                    if !child.is_empty() {
                        out.insert(child.to_string());
                    }
                }
            } else if let Some(rest) = k.strip_prefix(&f_prefix) {
                if rest.contains('/') {
                    if let Some(child) = rest.split('/').next() {
                        if !child.is_empty() {
                            out.insert(child.to_string());
                        }
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

pub fn remove_tree(path: &Path) {
    let Some(st) = storage() else {
        return;
    };
    let norm = norm_path(path);
    let f_exact = file_key(&norm);
    let d_exact = dir_key(&norm);
    let f_prefix = format!("{}{}/", FILE_PREFIX, norm);
    let d_prefix = format!("{}{}/", DIR_PREFIX, norm);

    let mut to_remove = Vec::new();
    let len = st.length().unwrap_or(0);
    for i in 0..len {
        if let Ok(Some(k)) = st.key(i) {
            if k == f_exact || k == d_exact || k.starts_with(&f_prefix) || k.starts_with(&d_prefix) {
                to_remove.push(k);
            }
        }
    }
    for k in to_remove {
        let _ = st.remove_item(&k);
    }
}
