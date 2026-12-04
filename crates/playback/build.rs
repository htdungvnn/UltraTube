fn main() {
    if std::env::var_os("CARGO_FEATURE_NATIVE_PLAYBACK").is_some() {
        pkg_config::Config::new()
            .atleast_version("2.0")
            .probe("mpv")
            .expect("native-playback feature requires libmpv development files (pkg-config 'mpv')");
    }
}
