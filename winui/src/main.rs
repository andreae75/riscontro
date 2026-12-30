//! Riscontro per Windows: la finestra WinUI 3. Il confronto e i testi stanno in `riscontro-nucleo`.

// Nella versione finale niente finestra nera del terminale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod carattere;
#[cfg(windows)]
mod elenco;
#[cfg(windows)]
mod finestra;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod foglio;
#[cfg(windows)]
mod sistema;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let argomenti: Vec<_> = std::env::args_os().skip(1).collect();
    // Un file aperto dall'elenco delle cartelle: non è un'opzione per le persone.
    let da_noi = argomenti.first().is_some_and(|a| a == finestra::SERIE);
    if !da_noi && let Some(r) = riscontro_nucleo::riga::risposta(&argomenti) {
        sistema::scrivi_nel_terminale(&r.testo, r.errore());
        return r.codice.into();
    }
    finestra::avvia();
    std::process::ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Questa è la finestra per Windows.");
}
