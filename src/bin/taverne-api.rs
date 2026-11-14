#[path = "../adventures.rs"]
mod adventures;
#[path = "../../server/announce.rs"]
mod announce;
#[path = "../../server/api.rs"]
mod api;
#[path = "../../server/characters_api.rs"]
mod characters_api;
#[path = "../group.rs"]
mod group;
#[path = "../../server/jukebox_api.rs"]
mod jukebox_api;
#[path = "../protocol.rs"]
mod protocol;
#[tokio::main]
async fn main() {
    if let Err(e) = api::run().await {
        eprintln!("API native : {e}");
        std::process::exit(1)
    }
}
