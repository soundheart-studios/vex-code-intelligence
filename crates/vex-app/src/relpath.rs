//! Repo-relative paths as stored and printed: always `/`-separated, as git
//! and Cortex write them. On macOS and Linux this is exactly the path's
//! text; on Windows the native `\` separators become `/`, so the index,
//! chunk ids and every output are the same on every platform.

use std::path::Path;

/// The text of a relative path, `/`-separated.
pub fn to_string(rel: &Path) -> String {
    #[cfg(not(windows))]
    return rel.to_string_lossy().into_owned();
    #[cfg(windows)]
    return rel.to_string_lossy().replace('\\', "/");
}

/// `std::fs::canonicalize`, without the `\\?\` prefix Windows adds (which
/// would make a canonical root differ from every path the user gives).
/// Exactly `std::fs::canonicalize` everywhere else.
pub fn canonicalize(path: &Path) -> std::io::Result<std::path::PathBuf> {
    dunce::canonicalize(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_reads_with_forward_slashes() {
        assert_eq!(to_string(Path::new("a/b/c.py")), "a/b/c.py");
        assert_eq!(to_string(Path::new("")), "");
    }

    #[cfg(windows)]
    #[test]
    fn windows_separators_become_forward_slashes() {
        assert_eq!(to_string(Path::new(r"a\b\c.py")), "a/b/c.py");
    }
}
