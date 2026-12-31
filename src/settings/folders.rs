use std::{env, path::PathBuf};

pub fn home(var: &str, fallback: &str) -> PathBuf {
    Some(var)
        .filter(|v| !v.is_empty())
        .and_then(env::var_os)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}

pub fn config() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("jejeg")
}

pub fn data() -> PathBuf {
    home("XDG_DATA_HOME", ".local/share").join("jejeg")
}

pub fn program() -> std::io::Result<PathBuf> {
    let p = env::current_exe()?;
    Ok(p.to_str()
        .and_then(|s| s.strip_suffix(" (deleted)"))
        .map(PathBuf::from)
        .unwrap_or(p))
}
