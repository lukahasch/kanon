use std::time::SystemTime;

use ariadne::FnCache;
use fern::colors::{Color, ColoredLevelConfig};
use kanon::{ctx, parser::parse, reload};
use log::{debug, error, info};
use reedline::{DefaultPrompt, Reedline, Signal};
use subsecond::HotFn;

pub fn editor() {
    let mut line_editor = Reedline::create();
    let prompt = DefaultPrompt::default();

    loop {
        match line_editor.read_line(&prompt) {
            Ok(Signal::Success(input)) => {
                debug!("User input: {:?}", input);
                if input.trim() == "exit" {
                    break;
                }
                let parse = parse(&input, "repl");
                match parse {
                    Ok(expr) => {
                        println!("{}", expr);
                    }
                    Err(errs) => {
                        let mut cache =
                            FnCache::new(move |_: &&'static str| Ok::<_, ()>(input.to_string()));
                        for err in errs {
                            _ = err.report().print(&mut cache);
                        }
                    }
                }
            }
            Ok(Signal::CtrlC) | Ok(Signal::CtrlD) => {
                info!("Exiting...");
                break;
            }
            Err(err) => {
                error!("Error reading line: {}", err);
                break;
            }
        }
    }
}

fn main() {
    set_up_logging();

    if false {
        reload::on_change(HotFn::current(|| {
            let input = "10 * 10 + 10";
            let source = "test";
            let parse = parse(input, source);
            match parse {
                Ok(expr) => {
                    println!("{}", expr);
                }
                Err(errs) => {
                    for err in errs {
                        _ = err.report().print(FnCache::new(move |_: &&'static str| {
                            Ok::<_, ()>(input.to_string())
                        }));
                    }
                }
            }
        }));
    } else {
        editor();
    }
}

fn set_up_logging() {
    let colors_line = ColoredLevelConfig::new()
        .error(Color::Red)
        .warn(Color::Yellow)
        .info(Color::White)
        .debug(Color::White)
        .trace(Color::BrightBlack);

    let colors_level = colors_line.info(Color::Green);
    fern::Dispatch::new()
        .format(move |out, message, record| {
            out.finish(format_args!(
                "{color_line}[{date} {level} {target} {color_line}] {message}\x1B[0m",
                color_line = format_args!(
                    "\x1B[{}m",
                    colors_line.get_color(&record.level()).to_fg_str()
                ),
                date = humantime::format_rfc3339_seconds(SystemTime::now()),
                target = record.target(),
                level = colors_level.color(record.level()),
                message = message,
            ));
        })
        .level(log::LevelFilter::Info)
        .chain(std::io::stdout())
        .chain(fern::log_file("output.log").expect("failed to open log file for writing"))
        .apply()
        .unwrap();
}
