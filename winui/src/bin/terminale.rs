//! `Riscontro.com`: Riscontro visto dal terminale di Windows.
//!
//! La shell non aspetta i programmi con la finestra e non ne raccoglie il testo. Scrivendo
//! `riscontro` Windows sceglie il `.com` prima dell'`.exe`: questo risponde alle opzioni come un
//! programma da terminale, e per il resto apre la finestra di `Riscontro.exe`, che gli sta accanto.

use std::io::Write;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let argomenti: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(r) = riscontro_nucleo::riga::risposta(&argomenti) {
        // Se chi legge ha già chiuso non è un errore.
        let _ = if r.errore() {
            std::io::stderr().write_all(r.testo.as_bytes())
        } else {
            std::io::stdout().write_all(r.testo.as_bytes())
        };
        return r.codice.into();
    }
    let esito = std::env::current_exe().and_then(|p| {
        let mut finestra = Command::new(p.with_file_name("Riscontro.exe")).args(&argomenti).spawn()?;
        // Con due file può averlo chiamato `git difftool`, che intanto tiene i suoi provvisori.
        if argomenti.len() == 2 {
            finestra.wait()?;
        }
        Ok(())
    });
    match esito {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Riscontro.exe: {e}");
            ExitCode::from(2)
        }
    }
}
