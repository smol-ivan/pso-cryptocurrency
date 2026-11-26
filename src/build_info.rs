pub fn algorithm_version() -> String {
    let dirty_suffix = if env!("GIT_DIRTY") == "true" {
        ".dirty"
    } else {
        ""
    };
    format!(
        "{}+{}{}",
        env!("CARGO_PKG_VERSION"),
        env!("GIT_HASH"),
        dirty_suffix
    )
}
