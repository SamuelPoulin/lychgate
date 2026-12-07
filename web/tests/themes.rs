use lychgate::config::Config;

#[test]
fn every_bundled_theme_opens_from_the_bundle() {
    let themes = lychgate_web::themes();
    assert!(themes.iter().any(|t| t == lychgate_web::DEFAULT_THEME));
    for name in themes {
        let opened = lychgate_web::open(&name, &Config::default());
        assert!(opened.error.is_none(), "{name}: {:?}", opened.error);
        assert!(!opened.passes.is_empty() || name == "plain", "{name} has no layers");
    }
}
