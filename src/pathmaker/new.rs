use super::{GoesR, Identity, PathMaker, Sdo}; // trait objects
use serde::Deserialize;

/// Which pathmaker a source uses, and its parameters.  In TOML:
/// `pathmaker = { kind = "sdo", suffix = "_1024_0094.ogv" }`
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PathMakerConfig {
    Sdo { suffix: String },
    GoesR,
    Identity,
}

pub fn new(cfg: &PathMakerConfig) -> Box<dyn PathMaker> {
    match cfg {
        PathMakerConfig::Sdo { suffix } => Box::new(Sdo::new(suffix)),
        PathMakerConfig::GoesR => Box::<GoesR>::default(),
        PathMakerConfig::Identity => Box::<Identity>::default(),
    }
}
