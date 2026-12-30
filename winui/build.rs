//! Mette l'icona dentro il programma. `riscontro.ico` è ricavata da `data/riscontro.svg` (16–256 pixel).

fn main() {
    println!("cargo:rerun-if-changed=riscontro.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut risorse = winresource::WindowsResource::new();
    risorse.set_icon("riscontro.ico");
    // Il nome che Windows mostra in "Apri con" e in Gestione attività.
    risorse.set("FileDescription", "Riscontro");
    risorse.set("ProductName", "Riscontro");
    risorse
        .compile()
        .expect("impossibile aggiungere l'icona al programma");
}
