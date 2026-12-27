//! BlockForge CLI (`forge`).
//!
//! Subcommands:
//! * `forge run <file> [--frames N] [--seed S]` — compile and run headlessly
//! * `forge disasm <file>` — print compiled bytecode
//! * `forge to-json <file>` — convert text script (`.bf`) -> block JSON (`.bfproj`)
//! * `forge to-text <file>` — convert block JSON (`.bfproj`) -> text script (`.bf`)
//! * `forge bench [--sprites N] [--frames F]` — benchmark compiler + VM + world

use forge_lang::{build, compile, load_project_str, print_project, to_json_pretty};
use forge_world::Game;
use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::Instant;

fn usage() {
    eprintln!(
        "BlockForge CLI\n\
         Usage:\n  \
           forge run <project.bf|project.bfproj> [--frames N] [--seed S]\n  \
           forge disasm <project.bf|project.bfproj>\n  \
           forge to-json <project.bf>\n  \
           forge to-text <project.bfproj>\n  \
           forge bench [--clones N] [--frames F]"
    );
}

fn read_source(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("failed to read `{path}`: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return ExitCode::from(2);
    };
    let res = match cmd {
        "run" => cmd_run(&args[1..]),
        "disasm" => cmd_disasm(&args[1..]),
        "to-json" => cmd_convert(&args[1..], true),
        "to-text" => cmd_convert(&args[1..], false),
        "bench" => cmd_bench(&args[1..]),
        "-h" | "--help" | "help" => {
            usage();
            Ok(())
        }
        other => Err(format!("unknown subcommand `{other}`")),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_run(args: &[String]) -> Result<(), String> {
    let Some(path) = args.first() else {
        return Err("missing project file path".into());
    };
    let mut max_frames: u64 = 600;
    let mut seed: Option<u64> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--frames" => {
                i += 1;
                max_frames = args
                    .get(i)
                    .ok_or("--frames requires a number")?
                    .parse()
                    .map_err(|_| "invalid --frames")?;
            }
            "--seed" => {
                i += 1;
                seed = Some(
                    args.get(i)
                        .ok_or("--seed requires a number")?
                        .parse()
                        .map_err(|_| "invalid --seed")?,
                );
            }
            other => return Err(format!("unknown flag `{other}`")),
        }
        i += 1;
    }

    let src = read_source(path)?;
    let prog = build(&src)?;
    let mut game = Game::new(&prog);
    if let Some(s) = seed {
        game.vm.seed(s);
    }
    let dt = 1.0 / 60.0;
    let t0 = Instant::now();
    for _ in 0..max_frames {
        game.frame(dt);
        if game.vm.is_idle() && game.world.novel.dialog.is_none() && game.world.novel.choices.is_none() {
            break;
        }
    }
    let elapsed = t0.elapsed();
    let st = game.vm.stats();
    eprintln!(
        "[forge] finished {} frames ({} instances, {} active threads, {} bytecode ops) in {:.2?}",
        st.frames,
        st.instances,
        st.threads,
        prog.op_count(),
        elapsed
    );
    Ok(())
}

fn cmd_disasm(args: &[String]) -> Result<(), String> {
    let Some(path) = args.first() else {
        return Err("missing project file path".into());
    };
    let src = read_source(path)?;
    let ast = load_project_str(&src)?;
    let prog = compile(&ast).map_err(|errs| {
        errs.iter()
            .map(|e| format!("error: {e}"))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    print!("{}", prog.disasm());
    Ok(())
}

fn cmd_convert(args: &[String], to_json: bool) -> Result<(), String> {
    let Some(path) = args.first() else {
        return Err("missing project file path".into());
    };
    let src = read_source(path)?;
    let ast = load_project_str(&src)?;
    if to_json {
        println!("{}", to_json_pretty(&ast)?);
    } else {
        print!("{}", print_project(&ast));
    }
    Ok(())
}

fn cmd_bench(args: &[String]) -> Result<(), String> {
    let mut clones: usize = 2000;
    let mut frames: usize = 300;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--clones" => {
                i += 1;
                clones = args
                    .get(i)
                    .ok_or("--clones requires a number")?
                    .parse()
                    .map_err(|_| "invalid --clones")?;
            }
            "--frames" => {
                i += 1;
                frames = args
                    .get(i)
                    .ok_or("--frames requires a number")?
                    .parse()
                    .map_err(|_| "invalid --frames")?;
            }
            other => return Err(format!("unknown flag `{other}`")),
        }
        i += 1;
    }

    let script = format!(
        r#"
global bounces = 0

sprite Particle {{
    when start {{
        hide()
        repeat {clones} {{
            clone()
        }}
    }}

    when cloned {{
        show()
        set_shape("circle")
        set_size(8, 8)
        goto(random(-400, 400), random(-220, 220))
        set_velocity(random(-180, 180), random(-180, 180))
        forever {{
            if touching_edge() {{
                bounce_on_edge()
                bounces += 1
            }}
        }}
    }}
}}
"#
    );

    let tc = Instant::now();
    let prog = build(&script)?;
    let compile_time = tc.elapsed();

    let mut game = Game::new(&prog);
    game.world.echo_log = false;
    game.vm.seed(12345);
    // Frame 0 spawns clones
    game.frame(1.0 / 60.0);

    let tr = Instant::now();
    for _ in 0..frames {
        game.frame(1.0 / 60.0);
    }
    let run_time = tr.elapsed();
    let fps = frames as f64 / run_time.as_secs_f64();
    let st = game.vm.stats();
    println!(
        "Benchmark: {} clones x {} frames\n  \
         compile : {:.2?} ({} ops)\n  \
         simulate: {:.2?} ({:.0} FPS, {:.2} us/frame)\n  \
         threads : {} active, bounces={}",
        clones,
        frames,
        compile_time,
        prog.op_count(),
        run_time,
        fps,
        run_time.as_secs_f64() * 1e6 / frames as f64,
        st.threads,
        game.vm.global("bounces").unwrap()
    );
    Ok(())
}
