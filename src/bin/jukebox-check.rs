//! Read-only playback diagnostic: the group code arrives on stdin, never in argv.
#[path = "../local_youtube.rs"]
mod local_youtube;
#[path = "../model.rs"]
mod model;
#[path = "../music.rs"]
mod music;
#[path = "../../server/process_tree.rs"]
mod process_tree;
#[path = "../protocol.rs"]
mod protocol;
#[path = "../youtube.rs"]
mod youtube;
use std::{
    io::Read,
    time::{Duration, Instant},
};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("Usage: jukebox-check local <YouTube id> | search <query> | <API HTTPS> <YouTube id> (code on stdin)");
        std::process::exit(2);
    }
    if args[1] == "search" {
        match local_youtube::search(&args[2]) {
            Ok(songs) if !songs.is_empty() => {
                println!("{}", serde_json::to_string(&songs).unwrap())
            }
            other => {
                eprintln!("Recherche sans résultat : {other:?}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut code = String::new();
    let mut player = if args[1] == "local" {
        music::MusicPlayer::start_youtube(args[2].clone(), 0)
    } else {
        std::io::stdin()
            .take(1024)
            .read_to_string(&mut code)
            .unwrap();
        music::MusicPlayer::start_remote(args[1].clone(), code.trim().into(), args[2].clone(), 0)
    };
    let start = Instant::now();
    let mut samples = 0usize;
    let mut energy = 0f64;
    let outcome = loop {
        if start.elapsed() > Duration::from_secs(65) {
            break "timeout".to_string();
        }
        match player.events.recv_timeout(Duration::from_secs(1)) {
            Ok(music::MusicEvent::Frame(frame)) => {
                samples += frame.len();
                energy += frame
                    .iter()
                    .map(|v| (*v as f64 / 32768.).powi(2))
                    .sum::<f64>();
                if samples >= 960_000 {
                    break "ten_seconds_decoded".to_string();
                }
            }
            Ok(music::MusicEvent::Ended) => break "early_end".to_string(),
            Ok(music::MusicEvent::Error(e)) => break format!("error: {e}"),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break "disconnected".to_string()
            }
            Err(_) => {}
        }
    };
    player.close();
    println!(
        "{}",
        serde_json::json!({"outcome":outcome,"audio_seconds": samples as f64 / 96000.,"rms": (energy / samples.max(1) as f64).sqrt(),"elapsed_seconds":start.elapsed().as_secs_f64()})
    );
    if samples < 960_000 {
        std::process::exit(1);
    }
}
