use reflector::Config;
use std::path::Path;

#[test]
fn example_config_parses() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("config.example.toml");
    let c = Config::load(&p).unwrap();
    assert!(!c.sources.is_empty());
    let sdo = c.sources.find("sdo").unwrap();
    assert!(Path::new(&sdo.local).is_absolute(), "local joined onto store_root");
}
