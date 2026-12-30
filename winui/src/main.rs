//! Riscontro per Windows: la finestra WinUI 3. Il confronto e i testi stanno in `riscontro-nucleo`.

// Nella versione finale niente finestra nera del terminale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
fn main() {
    finestra::avvia();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Questa è la finestra per Windows.");
}
