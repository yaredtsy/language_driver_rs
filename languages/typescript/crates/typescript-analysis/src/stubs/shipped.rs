//! The stub files compiled into the analyzer.

// 🦀 `include_str!` reads a file when the crate is compiled, with a path relative to this `.rs` file. The text is inside the binary, so
// nothing is opened at run time (a library never touches a file).

/// `(origin, text)` of every shipped file, in a fixed order. The origin is the path as written in the repo.
pub(crate) const FILES: [(&str, &str); 1] = [(
    "stubs/react.toml",
    include_str!("../../../../stubs/react.toml"),
)];
