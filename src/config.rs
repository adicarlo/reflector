//! Mirror configuration, read from a TOML file.

use crate::pathmaker::PathMakerConfig;
use log::{info, warn};
use serde::Deserialize;
use std::collections::HashSet;
use std::env::{self, Args};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Debug, Deserialize)]
pub struct LoopCount(u8);

impl LoopCount {
    pub fn new(c: u8) -> Self {
        if c > 0 {
            Self(c)
        } else {
            Self(1)
        }
    }

    pub fn incr(&mut self) {
        self.0 += 1;
    }
}

impl Default for LoopCount {
    fn default() -> Self {
        Self(1)
    }
}

impl fmt::Display for LoopCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        write!(f, "{}", self.0)
    }
}

impl From<u8> for LoopCount {
    fn from(input: u8) -> Self {
        Self(input)
    }
}

impl From<&LoopCount> for u32 {
    fn from(input: &LoopCount) -> Self {
        input.0 as u32
    }
}

// note: be sure to update ../tests/config.rs and config.example.toml
// if fields change
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// base directory for sources whose `local` is relative
    pub store_root: Option<PathBuf>,
    pub sources: SourceConfigs,
    #[serde(default)]
    pub verbose: bool,
    #[serde(default)]
    pub loops: LoopCount,
    /// stop after this many download attempts, across all sources; for debugging
    pub max_downloads: Option<usize>,
}

impl Config {
    /// where to look for a config file, in order, absent `-c FILE`
    pub fn search_path() -> Vec<PathBuf> {
        let mut paths = vec![];
        let xdg = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        if let Some(d) = xdg {
            paths.push(d.join("reflector/config.toml"));
        }
        paths.push(PathBuf::from("/etc/reflector/config.toml"));
        paths
    }

    /// the first existing file in `search_path()`
    pub fn find() -> Result<PathBuf, ConfigError> {
        let paths = Self::search_path();
        if let Some(p) = paths.iter().find(|p| p.is_file()) {
            return Ok(p.clone());
        }
        Err(ConfigError::NoConfigFile(paths))
    }

    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let s = fs::read_to_string(path).map_err(|e| ConfigError::Read(path.to_path_buf(), e))?;
        Self::from_str(&s).map_err(|e| ConfigError::InFile(path.to_path_buf(), Box::new(e)))
    }

    /// join relative source `local` dirs onto `store_root`
    fn resolve_locals(&mut self) {
        if let Some(root) = &self.store_root {
            for src in self.sources.0.iter_mut() {
                if Path::new(&src.local).is_relative() {
                    src.local = root.join(&src.local).display().to_string();
                }
            }
        }
    }
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        write!(
            f,
            "{} sources {}",
            self.sources.len(),
            match self.verbose {
                true => "verbose",
                false => "",
            }
        )
    }
}

/// parse TOML text, resolve relative paths, and validate
impl FromStr for Config {
    type Err = ConfigError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut cfg: Config = toml::from_str(s).map_err(ConfigError::Parse)?;
        cfg.resolve_locals();
        cfg.sources.check_unique()?;
        Ok(cfg)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceConfig {
    pub name: String,
    pub abbrev: String,
    pub remote: String,
    /// local store dir; relative paths are joined onto `Config::store_root`
    pub local: String,
    pub pathmaker: PathMakerConfig,
    /// period between captures, in seconds
    pub period: u64,
    /// seconds after midnight to offset all times
    pub offset: Option<u64>,
    /// loop periods, in seconds
    pub loop_period: Option<u64>,
    pub flatten: Option<bool>,
}

impl fmt::Display for SourceConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        write!(
            f,
            "<SourceConfig {} l: {} r: {}>",
            self.name, self.local, self.remote
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SourceConfigs(Vec<SourceConfig>);

impl SourceConfigs {
    pub fn new(sc: SourceConfig) -> Self {
        SourceConfigs(vec![sc])
    }

    pub fn empty() -> Self {
        SourceConfigs(vec![])
    }

    pub fn push(&mut self, c: SourceConfig) {
        self.0.push(c)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn inner(&self) -> Vec<SourceConfig> {
        self.0.clone()
    }

    /// look up a source by name or abbrev
    pub fn find(&self, s: &str) -> Option<&SourceConfig> {
        // FIXME: lowercase too?
        self.0.iter().find(|c| c.name == s || c.abbrev == s)
    }

    fn check_unique(&self) -> Result<(), ConfigError> {
        let mut names = HashSet::new();
        let mut abbrevs = HashSet::new();
        for s in &self.0 {
            if !names.insert(&s.name) {
                return Err(ConfigError::DuplicateSource(s.name.clone()));
            }
            if !abbrevs.insert(&s.abbrev) {
                return Err(ConfigError::DuplicateSource(s.abbrev.clone()));
            }
        }
        Ok(())
    }
}

impl IntoIterator for SourceConfigs {
    type Item = SourceConfig;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[derive(Debug)]
pub enum ConfigError {
    NoConfigFile(Vec<PathBuf>),
    Read(PathBuf, io::Error),
    Parse(toml::de::Error),
    InFile(PathBuf, Box<ConfigError>),
    DuplicateSource(String),
    UnknownSource(String),
    UnknownFlag(char),
    UnknownOption(String),
    MissingArgument(char),
    BadArgument(char, String),
}

/// A very naive command line argument processor.  Loads the config file
/// (`-c FILE`, else the first of `Config::search_path()`), then narrows
/// to any sources named on the command line; none named means all.
///
/// Flags: `-v` verbose, `-l` one more loop (repeatable), `-c FILE`,
/// `-n N` stop after N download attempts.
impl TryFrom<Args> for Config {
    type Error = ConfigError;

    fn try_from(args: Args) -> Result<Self, Self::Error> {
        let mut path = None;
        let mut verbose = false;
        let mut extra_loops = 0;
        let mut max_downloads = None;
        let mut names = vec![];

        let mut args = args.skip(1);
        while let Some(a) = args.next() {
            if a.starts_with('-') {
                match a.chars().nth(1) {
                    Some('v') => verbose = true,
                    Some('l') => extra_loops += 1,
                    Some('c') => match args.next() {
                        Some(p) => path = Some(PathBuf::from(p)),
                        None => return Err(ConfigError::MissingArgument('c')),
                    },
                    Some('n') => match args.next() {
                        Some(n) => match n.parse::<usize>() {
                            Ok(n) => max_downloads = Some(n),
                            Err(_) => return Err(ConfigError::BadArgument('n', n)),
                        },
                        None => return Err(ConfigError::MissingArgument('n')),
                    },
                    Some(x) => return Err(ConfigError::UnknownFlag(x)),
                    None => return Err(ConfigError::UnknownOption(a)),
                }
            } else {
                names.push(a);
            }
        }

        let path = match path {
            Some(p) => p,
            None => Config::find()?,
        };
        info!("loading config {}", path.display());
        let mut c = Config::load(&path)?;
        c.verbose |= verbose;
        for _ in 0..extra_loops {
            c.loops.incr();
        }
        if max_downloads.is_some() {
            c.max_downloads = max_downloads;
        }

        if !names.is_empty() {
            let mut sources = SourceConfigs::empty();
            for n in names {
                match c.sources.find(&n) {
                    Some(s) => {
                        info!("matched on {}", n);
                        sources.push(s.clone());
                    }
                    None => {
                        warn!("no matches for {}", n);
                        return Err(ConfigError::UnknownSource(n));
                    }
                }
            }
            c.sources = sources;
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::Mirror;
    use crate::{display_duration, display_systime, CaptureMissing, StandardTimeRange, TimeRange};
    use std::time::{Duration, SystemTime};

    const SOURCE: &str = r#"
[[sources]]
name      = "Solar Data Observatory"
abbrev    = "sdo"
remote    = "https://sdo.gsfc.nasa.gov/assets/img/dailymov"
local     = "sdo"
pathmaker = { kind = "sdo", suffix = "_1024_0094.ogv" }
period    = 86400
"#;

    #[test]
    fn store_root_and_find() {
        let c = Config::from_str(&format!("store_root = \"/srv/sat\"\n{SOURCE}")).unwrap();
        let s = c.sources.find("sdo").unwrap();
        assert_eq!(s.local, "/srv/sat/sdo");
        assert_eq!(
            s.pathmaker,
            PathMakerConfig::Sdo {
                suffix: "_1024_0094.ogv".to_string()
            }
        );
        assert!(c.sources.find("Solar Data Observatory").is_some());
        assert!(c.sources.find("nope").is_none());
        assert_eq!(u32::from(&c.loops), 1);
        assert!(c.max_downloads.is_none());

        // no store_root: relative stays relative
        let c = Config::from_str(SOURCE).unwrap();
        assert_eq!(c.sources.find("sdo").unwrap().local, "sdo");
    }

    #[test]
    fn duplicate_sources_rejected() {
        let s = format!("{SOURCE}{SOURCE}");
        assert!(matches!(
            Config::from_str(&s),
            Err(ConfigError::DuplicateSource(_))
        ));
    }

    #[test]
    fn bad_pathmakers_rejected() {
        for pm in [
            r#"{ kind = "sdo" }"#,
            r#"{ kind = "nope" }"#,
            r#""SDO _1024_0094.ogv""#,
        ] {
            let s = SOURCE.replace(
                r#"{ kind = "sdo", suffix = "_1024_0094.ogv" }"#,
                pm,
            );
            assert!(
                matches!(Config::from_str(&s), Err(ConfigError::Parse(_))),
                "pathmaker {pm} should not parse"
            );
        }
    }

    /// a source from the installed config file, for the network tests
    fn configured(abbrev: &str) -> SourceConfig {
        let p = Config::find().expect("network tests need a config file");
        let c = Config::load(&p).unwrap();
        c.sources
            .find(abbrev)
            .unwrap_or_else(|| panic!("no source '{abbrev}' in {}", p.display()))
            .clone()
    }

    fn assert_valid_mirror(m: &Mirror) {
        let now = SystemTime::now();
        let lr = m.loop_range();
        let expect = TimeRange::new(now - m.loop_period, now).unwrap();
        assert!(lr.equal_by_seconds(&expect), "expect {} == {}", lr, expect);
        let cap = m.loop_captures();
        assert!(
            cap.len_all() > 5,
            "length {} doesn't meet reasonable minimum captures",
            cap.len_all()
        );

        // assert the latest in the capture missing list exists
        if let Some(c) = cap.missing.back() {
            assert!(
                c.time < now,
                "{} vs {}",
                display_systime(&c.time),
                display_systime(&now)
            );
            assert!(
                m.exists(&c.resource).unwrap(),
                "{c} at {} doesn't exist at time {} (now {})",
                m.url(&c.resource).unwrap(),
                display_systime(&c.time),
                display_systime(&now)
            );
        }

        // assert the latest in the capture list exists
        // if let Some(c) = cap.list.back() {
        //     assert!(m.remote_client.exists(c));
        // }
    }

    fn assert_has_captures(m: &Mirror) {
        let mut cap = m.loop_captures();
        assert!(!cap.is_empty());
        let fc = cap.next().unwrap(); // first capture
        assert!(fc.valid(), "first capture is valid");
    }

    fn assert_missing(m: &mut Mirror, miss: &CaptureMissing) {
        assert!(m.local.get(&miss.path).is_err());
        assert!(!miss.resource.is_empty());
    }

    fn assert_alpha_omega(m: &mut Mirror) {
        let mut cl = m.loop_captures();
        let cap = cl.next().unwrap();
        assert!(cap.valid(), "capture valid");
        assert!(cap.path.exists(), "first capture path exists");

        if let Some(miss) = cl.missing.pop_front() {
            assert_missing(m, &miss);
            m.get_missing(&miss).expect("get_missing(front) results");
        }

        if let Some(miss) = cl.missing.pop_back() {
            assert_missing(m, &miss);
            m.get_missing(&miss).expect("get_missing(back) results");
        }
    }

    #[test]
    #[ignore]
    fn sdo_mirror() {
        let s = configured("sdo");
        let mut m = Mirror::try_from(s).unwrap();
        assert_valid_mirror(&m);

        // hardcoded sanity check
        let lp = Duration::new(28 * 24 * 60 * 60, 0);
        assert_eq!(m.loop_period, lp, "actual vs expected loop period");

        // unsafely assume *something* is in our repository
        assert_has_captures(&m);

        assert_alpha_omega(&mut m);
    }

    #[test]
    #[ignore]
    fn sdo_capturelist() {
        let m = Mirror::try_from(configured("sdo")).unwrap();
        let c = m.loop_captures();
        // this mirror uses 24 hours per capture with a 28 day loop period
        assert_eq!(28, c.len_all());

        let latest = c.latest().unwrap();
        let since = latest.time.elapsed().unwrap();
        assert!(
            since < Duration::new(60 * 60 * 24, 0),
            "{} not recent",
            display_duration(&since),
        );

        let r = TimeRange::from(StandardTimeRange::AllDayYesterday);
        let c = m.captures_in_range(&r);
        println!("all day yesterday captures: {}", c);
        assert!(!c.is_empty());
        assert_eq!(1, c.len_all());

        // SDO captures around 9:15pm per day, thus a time range from
        // midnight to 9pm (21 hours) should have no captures
        let r = TimeRange::from((r.from, r.to - Duration::from_secs(3 * 60 * 60)));
        let c = m.captures_in_range(&r);
        println!("partial day yesterday captures: {}", c);
        assert!(c.is_empty());
        assert_eq!(0, c.len_all());
    }

    #[test]
    #[ignore]
    fn abi_truecolor() {
        let s = configured("goesabi");
        let mut m = Mirror::try_from(s).unwrap();
        assert_valid_mirror(&m);

        // FIXME: unsafe assumption
        assert_has_captures(&m);

        assert_alpha_omega(&mut m);
    }
}
