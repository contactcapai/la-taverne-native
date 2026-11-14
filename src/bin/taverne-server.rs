#[path = "../protocol.rs"]
mod protocol;
#[path = "../../server/relay.rs"]
mod relay;
fn main() {
    let address = std::env::var("TAVERNE_BIND").unwrap_or_else(|_| "127.0.0.1:8790".into());
    let code = std::env::var("TAVERNE_GROUP_CODE")
        .expect("Définir TAVERNE_GROUP_CODE (au moins 12 caractères)");
    if code.len() < 12 {
        eprintln!("Code requis : au moins 12 caractères");
        std::process::exit(2)
    }
    let listener = std::net::TcpListener::bind(&address).expect("Adresse indisponible");
    if !listener.local_addr().unwrap().ip().is_loopback() {
        eprintln!("Ce relais de test accepte uniquement une adresse loopback.");
        std::process::exit(2)
    }
    println!(
        "La Taverne — relais natif local sur {}",
        listener.local_addr().unwrap()
    );
    if let Err(e) = relay::serve(
        listener,
        code,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    ) {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
