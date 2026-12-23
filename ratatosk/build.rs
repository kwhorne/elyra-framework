//! Embeds the framework's guides (`docs/*.md`, and each component's page in
//! `docs/ui/`) for `rata mcp dev`'s `search_docs`, and the CHANGELOG for its
//! `upgrade_notes`, so an agent can read them with no network. Releases are
//! built from the repository, where `../docs` is; a build without it embeds
//! none, and the tools say so.

use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = String::from(
        "/// The framework's guides: (path under `docs/`, text).\npub const DOCS: &[(&str, &str)] = &[\n",
    );
    for (dir, prefix) in [("docs", ""), ("docs/ui", "ui/")] {
        let dir = root.join(dir);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "md"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for path in &files {
            let name = format!("{prefix}{}", path.file_name().unwrap().to_string_lossy());
            out.push_str(&format!("    ({name:?}, {}),\n", include(path)));
        }
    }
    out.push_str("];\n");
    let changelog = root.join("CHANGELOG.md");
    out.push_str(&format!(
        "/// The framework's CHANGELOG, up to this release.\npub const CHANGELOG: &str = {};\n",
        if changelog.is_file() {
            include(&changelog)
        } else {
            "\"\"".to_owned()
        }
    ));
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("docs.rs");
    std::fs::write(dest, out).unwrap();
}

/// `include_str!` of `path`, and a rebuild when it changes.
fn include(path: &Path) -> String {
    println!("cargo:rerun-if-changed={}", path.display());
    let absolute = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    format!("include_str!({:?})", absolute.display().to_string())
}
