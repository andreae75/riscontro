//! Scrivere un file senza rischiare di perderlo: prima tutto in un file provvisorio lì
//! accanto, poi al posto di quello vecchio. Se qualcosa va storto prima, il vecchio è intatto.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Un nome libero nella stessa cartella: deve stare sullo stesso disco per poterlo rinominare.
fn provvisorio(accanto: &Path) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    accanto.with_file_name(format!(".riscontro-{}-{n}.tmp", std::process::id()))
}

fn sola_lettura() -> io::Error {
    io::Error::from(io::ErrorKind::PermissionDenied)
}

/// Mette `byte` nel file. Un collegamento simbolico resta tale: si scrive il file a cui punta.
pub fn scrivi(percorso: &Path, byte: &[u8]) -> io::Result<()> {
    let vero = fs::canonicalize(percorso).unwrap_or_else(|_| percorso.to_path_buf());
    let vecchio = fs::metadata(&vero).ok();
    // Mai al posto di un dispositivo: `git difftool` passa `/dev/null` per i file che mancano.
    if vecchio.as_ref().is_some_and(|m| !m.is_file()) {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    if vecchio.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(sola_lettura());
    }
    let tmp = provvisorio(&vero);
    let creato = File::options().write(true).create_new(true).open(&tmp);
    let mut f = match creato {
        Ok(f) => f,
        // Nella cartella non si può creare niente, ma il file si può forse scrivere lo stesso.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied && vecchio.is_some() => {
            return sul_posto(&vero, byte);
        }
        Err(e) => return Err(e),
    };
    let esito = (|| {
        f.write_all(byte)?;
        f.sync_all()?;
        #[cfg(unix)]
        if let Some(v) = &vecchio {
            use std::os::unix::fs::MetadataExt;
            let n = f.metadata()?;
            // Rinominando si perderebbero il proprietario o gli altri nomi del file.
            if v.nlink() > 1 || v.uid() != n.uid() || v.gid() != n.gid() {
                return Ok(false);
            }
            fs::set_permissions(&tmp, v.permissions())?;
        }
        Ok(true)
    })();
    drop(f);
    match esito {
        Ok(true) => posa(&tmp, &vero, vecchio.is_some()),
        Ok(false) => {
            let _ = fs::remove_file(&tmp);
            sul_posto(&vero, byte)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn sul_posto(percorso: &Path, byte: &[u8]) -> io::Result<()> {
    let mut f = File::options().write(true).truncate(true).open(percorso)?;
    f.write_all(byte)?;
    f.sync_all()
}

/// Il provvisorio prende il posto del file. Se non riesce, il provvisorio si toglie.
fn posa(tmp: &Path, dove: &Path, c_era: bool) -> io::Result<()> {
    let esito = sostituisci(tmp, dove, c_era);
    if esito.is_err() {
        let _ = fs::remove_file(tmp);
    }
    esito
}

#[cfg(not(windows))]
fn sostituisci(tmp: &Path, dove: &Path, _c_era: bool) -> io::Result<()> {
    fs::rename(tmp, dove)
}

/// Su Windows `ReplaceFileW` conserva i permessi e gli attributi del file sostituito.
#[cfg(windows)]
fn sostituisci(tmp: &Path, dove: &Path, c_era: bool) -> io::Result<()> {
    use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
    use windows::core::HSTRING;
    if !c_era {
        return fs::rename(tmp, dove);
    }
    // SAFETY: i due percorsi sono stringhe terminate da zero che vivono per tutta la chiamata.
    unsafe {
        ReplaceFileW(
            &HSTRING::from(dove.as_os_str()),
            &HSTRING::from(tmp.as_os_str()),
            None,
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    }
    .map_err(io::Error::other)
}

/// Copia un file, un collegamento o una cartella intera. Le cartelle che mancano si creano.
/// Un file che c'è già viene sostituito: chi chiama l'ha già chiesto all'utente.
pub fn copia(da: &Path, a: &Path) -> io::Result<()> {
    if let Some(cartella) = a.parent() {
        fs::create_dir_all(cartella)?;
    }
    let m = fs::symlink_metadata(da)?;
    if m.is_dir() {
        return copia_cartella(da, a);
    }
    let destinazione = fs::symlink_metadata(a).ok();
    if destinazione.as_ref().is_some_and(|d| d.is_dir()) {
        // Un file non prende il posto di una cartella.
        return Err(io::Error::from(io::ErrorKind::IsADirectory));
    }
    if destinazione.as_ref().is_some_and(|d| !d.is_symlink() && d.permissions().readonly()) {
        return Err(sola_lettura());
    }
    let tmp = provvisorio(a);
    if m.is_symlink() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(fs::read_link(da)?, &tmp)?;
        #[cfg(not(unix))]
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    } else if m.is_file() {
        let esito = fs::copy(da, &tmp).and_then(|_| conserva_data(&m, &tmp));
        if let Err(e) = esito {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    } else {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    posa(&tmp, a, destinazione.is_some())
}

/// La copia tiene la data dell'originale. Se il file è di sola lettura non si può: pazienza.
fn conserva_data(m: &fs::Metadata, copia: &Path) -> io::Result<()> {
    if let (Ok(data), Ok(f)) = (m.modified(), File::options().write(true).open(copia)) {
        f.set_modified(data)?;
        f.sync_all()?;
    }
    Ok(())
}

fn copia_cartella(da: &Path, a: &Path) -> io::Result<()> {
    // L'elenco si prende prima di creare la destinazione: così copiare una cartella
    // dentro sé stessa non va avanti all'infinito.
    let nomi: Vec<_> = fs::read_dir(da)?
        .map(|v| v.map(|v| v.file_name()))
        .collect::<io::Result<_>>()?;
    if a.starts_with(da) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    fs::create_dir_all(a)?;
    for nome in nomi {
        copia(&da.join(&nome), &a.join(&nome))?;
    }
    Ok(())
}
