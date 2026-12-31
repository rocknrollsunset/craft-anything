use std::env;
use std::path::PathBuf;

/// Where notes live when the person does not pass `--data-dir`.
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("NOTEBOOK_DATA_DIR") {
        return PathBuf::from(dir);
    }
    if cfg!(windows) {
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Notebook");
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join("Library").join("Application Support").join("Notebook");
        }
    } else if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("notebook");
    } else if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("notebook");
    }
    PathBuf::from("notebook-data")
}

/// `--data-dir PATH` from the command line, if present.
pub fn data_dir_from_args(args: &[String]) -> PathBuf {
    args.windows(2).find(|w| w[0] == "--data-dir").map(|w| PathBuf::from(&w[1])).unwrap_or_else(default_data_dir)
}
