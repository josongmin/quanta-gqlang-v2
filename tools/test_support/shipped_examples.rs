use std::path::Path;

/// Every `*.qglang` under `examples/`, as repo-relative slash paths, sorted.
pub(crate) fn shipped_example_paths(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>, root: &Path) {
        // Fail closed: an unreadable or missing directory must not silently
        // shrink the corpus to nothing (a shorter corpus is not a pass).
        let entries = std::fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("read example directory {dir:?}: {err}"));
        for entry in entries {
            let entry = entry.unwrap_or_else(|err| panic!("read example entry in {dir:?}: {err}"));
            let path = entry.path();
            let kind = entry
                .file_type()
                .unwrap_or_else(|err| panic!("read example file type {path:?}: {err}"));
            assert!(
                !kind.is_symlink(),
                "example corpus must not follow symlinks: {path:?}"
            );
            if kind.is_dir() {
                walk(&path, out, root);
            } else if path.extension().is_some_and(|e| e == "qglang") {
                assert!(
                    kind.is_file(),
                    "shipped source is not a regular file: {path:?}"
                );
                let rel = path
                    .strip_prefix(root)
                    .expect("corpus file is under the repo root")
                    .components()
                    .map(|part| {
                        part.as_os_str()
                            .to_str()
                            .expect("example path must be UTF-8")
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(rel);
            }
        }
    }

    let examples = root.join("examples");
    let kind = std::fs::symlink_metadata(&examples)
        .unwrap_or_else(|err| panic!("read example directory type {examples:?}: {err}"))
        .file_type();
    assert!(
        kind.is_dir(),
        "example corpus root must be a real directory: {examples:?}"
    );

    let mut out = Vec::new();
    walk(&examples, &mut out, root);
    out.sort();
    out
}
