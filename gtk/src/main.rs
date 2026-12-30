//! Riscontro per Linux: la finestra GTK4. Il confronto e i testi stanno in `riscontro-nucleo`.

#[cfg(target_os = "linux")]
mod cartelle;
#[cfg(target_os = "linux")]
mod finestra;
#[cfg(target_os = "linux")]
mod lavagna;
#[cfg(target_os = "linux")]
mod testo;

#[cfg(target_os = "linux")]
fn main() -> gtk::glib::ExitCode {
    use gtk::gio;
    use gtk::prelude::*;

    // Ogni avvio è un programma a sé: `git difftool` aspetta che finisca, e intanto tiene i
    // suoi file provvisori.
    let app = gtk::Application::builder()
        .application_id(finestra::APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| {
        finestra::nuova(app);
    });
    app.connect_open(|app, file, _| {
        let percorsi: Vec<_> = file.iter().filter_map(|f| f.path()).collect();
        let f = finestra::nuova(app);
        match &percorsi[..] {
            [a, b, ..] => f.apri(a.clone(), b.clone()),
            _ => f.prepara(&percorsi),
        }
    });
    app.run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Questa è la finestra per Linux.");
}
