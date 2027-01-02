use reflector::{Capture, Config, Mirror, MirrorStatus};
use std::env;
use std::process::exit;

#[allow(dead_code)]
fn process_latest(_c: Capture) {
    // we need to scale this enormous PNG
    // use these rectangle coordinates:
    // (6212,3584)------------\
    // |                      |
    // \-----------(10376,5916)
    // which is: w 4164
    //           h 2332
    // fixme: adjust as needed to hit 16:9 exactly
    // scale this clipped area to 2k (1920 pixels)
}

fn main() {
    let cfg = Config::try_from(env::args()).expect("error with args");
    let Some(src) = cfg.sources.find("goesabi") else {
        eprintln!("no 'goesabi' source configured");
        exit(1);
    };
    match Mirror::try_from(src.clone()) {
        Ok(mut m) => match m.status() {
            Ok(MirrorStatus::Full(_) | MirrorStatus::Partial(_)) => eprintln!("ok to proceed"),
            Ok(_) => eprintln!("probably cannot proceed erm"),
            Err(e) => {
                eprintln!("mirror {} status error: {:?}", m.name, e);
                exit(2);
            }
        },
        Err(e) => {
            eprintln!("error setting up ABI mirror: {:?}", e);
            exit(1);
        }
    }
}
