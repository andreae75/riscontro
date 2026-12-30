//! Il confronto di due cartelle, sottocartelle comprese, leggendo il contenuto dei file.
//! I collegamenti simbolici non si seguono: si confronta dove puntano.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stato {
    Uguale,
    Diverso,
    SoloSx,
    SoloDx,
    /// Da una parte un file, dall'altra una cartella (o un collegamento).
    TipoDiverso,
    /// Non si è potuto leggere.
    Errore(String),
}

#[derive(Clone, Debug)]
pub struct Voce {
    /// Relativo alle due cartelle.
    pub percorso: PathBuf,
    /// Una cartella compare solo se c'è da una parte sola, e vale per tutto quello che contiene.
    pub cartella: bool,
    pub stato: Stato,
    pub misure: [Option<u64>; 2],
    pub date: [Option<SystemTime>; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Elenco {
    pub voci: Vec<Voce>,
    /// Quanti nomi sono stati saltati perché esclusi.
    pub esclusi: usize,
}

/// Quello che la finestra guarda mentre il confronto va avanti, e il modo per fermarlo.
#[derive(Default)]
pub struct Avanzamento {
    pub ferma: AtomicBool,
    pub visti: AtomicU64,
}

/// I nomi da saltare, come `.git;node_modules;*.tmp`. `*` vale per qualunque cosa.
#[derive(Clone, Debug, Default)]
pub struct Esclusioni(Vec<String>);

impl Esclusioni {
    pub fn leggi(testo: &str) -> Self {
        Esclusioni(
            testo.split(';').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(),
        )
    }

    pub fn vale(&self, nome: &str) -> bool {
        let nome = nome.to_lowercase();
        self.0.iter().any(|m| somiglia(m, &nome))
    }
}

fn somiglia(modello: &str, nome: &str) -> bool {
    let mut parti = modello.split('*');
    let prima = parti.next().unwrap_or_default();
    let Some(mut resto) = nome.strip_prefix(prima) else { return false };
    let mut parti: Vec<_> = parti.collect();
    // Senza asterischi il nome deve essere proprio quello.
    let Some(ultima) = parti.pop() else { return resto.is_empty() };
    for p in parti {
        match resto.find(p) {
            Some(i) => resto = &resto[i + p.len()..],
            None => return false,
        }
    }
    resto.ends_with(ultima)
}

fn interrotto() -> io::Error {
    io::Error::from(io::ErrorKind::Interrupted)
}

/// Confronta le due cartelle. `Err` se una delle due non si apre o se lo si è fermato
/// (`ErrorKind::Interrupted`); un file illeggibile invece diventa una voce con `Stato::Errore`.
pub fn confronta(sx: &Path, dx: &Path, via: &Esclusioni, a: &Avanzamento) -> io::Result<Elenco> {
    let mut elenco = Elenco::default();
    let nomi = [nomi(sx, via, &mut elenco.esclusi)?, nomi(dx, via, &mut elenco.esclusi)?];
    scendi([sx, dx], Path::new(""), nomi, via, a, &mut elenco)?;
    elenco.voci.sort_by_cached_key(|v| v.percorso.to_string_lossy().to_lowercase());
    Ok(elenco)
}

/// Su Windows `A.txt` e `a.txt` sono lo stesso file.
fn chiave(nome: &OsString) -> OsString {
    if cfg!(windows) { nome.to_string_lossy().to_lowercase().into() } else { nome.clone() }
}

type Nomi = BTreeMap<OsString, OsString>;

fn nomi(cartella: &Path, via: &Esclusioni, esclusi: &mut usize) -> io::Result<Nomi> {
    let mut nomi = Nomi::new();
    for voce in fs::read_dir(cartella)? {
        let nome = voce?.file_name();
        if via.vale(&nome.to_string_lossy()) {
            *esclusi += 1;
        } else {
            nomi.insert(chiave(&nome), nome);
        }
    }
    Ok(nomi)
}

fn scendi(
    radici: [&Path; 2],
    qui: &Path,
    [a, b]: [Nomi; 2],
    via: &Esclusioni,
    av: &Avanzamento,
    elenco: &mut Elenco,
) -> io::Result<()> {
    let mut tutti: Vec<&OsString> = a.keys().chain(b.keys()).collect();
    tutti.sort();
    tutti.dedup();
    for k in tutti {
        if av.ferma.load(Ordering::Relaxed) {
            return Err(interrotto());
        }
        let Some(nome) = a.get(k).or_else(|| b.get(k)) else { continue };
        let relativo = qui.join(nome);
        let percorsi = radici.map(|r| r.join(&relativo));
        let meta = [0, 1].map(|i| fs::symlink_metadata(&percorsi[i]).ok());
        if let [Some(x), Some(y)] = &meta
            && x.is_dir()
            && y.is_dir()
        {
            let dentro = nomi(&percorsi[0], via, &mut elenco.esclusi)
                .and_then(|x| Ok([x, nomi(&percorsi[1], via, &mut elenco.esclusi)?]));
            match dentro {
                Ok(n) => scendi(radici, &relativo, n, via, av, elenco)?,
                Err(e) => elenco.voci.push(Voce {
                    stato: Stato::Errore(e.to_string()),
                    ..voce(relativo, &meta)
                }),
            }
            continue;
        }
        match guarda(&percorsi, relativo, &meta, &av.ferma) {
            Ok(Some(v)) => elenco.voci.push(v),
            // Sparito mentre si guardava.
            Ok(None) => {}
            Err(e) => return Err(e),
        }
        av.visti.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

fn voce(percorso: PathBuf, meta: &[Option<Metadata>; 2]) -> Voce {
    Voce {
        percorso,
        cartella: meta.iter().flatten().any(|m| m.is_dir()),
        stato: Stato::Uguale,
        misure: [0, 1].map(|i| meta[i].as_ref().filter(|m| m.is_file()).map(Metadata::len)),
        date: [0, 1].map(|i| meta[i].as_ref().and_then(|m| m.modified().ok())),
    }
}

/// `Err` solo se fermato.
fn guarda(
    percorsi: &[PathBuf; 2],
    relativo: PathBuf,
    meta: &[Option<Metadata>; 2],
    ferma: &AtomicBool,
) -> io::Result<Option<Voce>> {
    let stato = match meta {
        [None, None] => return Ok(None),
        [Some(_), None] => Stato::SoloSx,
        [None, Some(_)] => Stato::SoloDx,
        [Some(a), Some(b)] if a.file_type() != b.file_type() => Stato::TipoDiverso,
        [Some(a), Some(b)] => {
            let uguali = if a.is_symlink() {
                fs::read_link(&percorsi[0]).and_then(|x| Ok(x == fs::read_link(&percorsi[1])?))
            } else if !a.is_file() {
                Err(io::Error::from(io::ErrorKind::Unsupported))
            } else if a.len() != b.len() {
                Ok(false)
            } else {
                stesso_contenuto(&percorsi[0], &percorsi[1], ferma)
            };
            match uguali {
                Ok(true) => Stato::Uguale,
                Ok(false) => Stato::Diverso,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(e) => Stato::Errore(e.to_string()),
            }
        }
    };
    Ok(Some(Voce { stato, ..voce(relativo, meta) }))
}

/// Guarda di nuovo una voce sola, dopo averla copiata o modificata. `None` se non c'è più.
/// Vale per i file: due cartelle vanno confrontate da capo.
pub fn riguarda(sx: &Path, dx: &Path, relativo: &Path) -> Option<Voce> {
    let percorsi = [sx.join(relativo), dx.join(relativo)];
    let meta = [0, 1].map(|i| fs::symlink_metadata(&percorsi[i]).ok());
    guarda(&percorsi, relativo.into(), &meta, &AtomicBool::new(false)).ok().flatten()
}

/// I due file hanno gli stessi byte?
pub fn stesso_contenuto(a: &Path, b: &Path, ferma: &AtomicBool) -> io::Result<bool> {
    const PEZZO: usize = 256 * 1024;
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut x, mut y) = (vec![0; PEZZO], vec![0; PEZZO]);
    loop {
        if ferma.load(Ordering::Relaxed) {
            return Err(interrotto());
        }
        let n = riempi(&mut a, &mut x)?;
        let m = riempi(&mut b, &mut y)?;
        if x[..n] != y[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// `read` può dare meno di quanto si chiede: si insiste fino a riempire o alla fine del file.
fn riempi(f: &mut File, dove: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < dove.len() {
        match f.read(&mut dove[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::scrivi;

    struct Prova(PathBuf);
    impl Prova {
        fn nuova(nome: &str) -> Self {
            let p = std::env::temp_dir().join(format!("riscontro-{nome}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(p.join("a")).unwrap();
            fs::create_dir_all(p.join("b")).unwrap();
            Prova(p)
        }
        fn metti(&self, dove: &str, cosa: &str) {
            let p = self.0.join(dove);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, cosa).unwrap();
        }
        fn elenco(&self, via: &str) -> Vec<(String, Stato)> {
            confronta(
                &self.0.join("a"),
                &self.0.join("b"),
                &Esclusioni::leggi(via),
                &Avanzamento::default(),
            )
            .unwrap()
            .voci
            .into_iter()
            .map(|v| (v.percorso.to_string_lossy().replace('\\', "/"), v.stato))
            .collect()
        }
    }
    impl Drop for Prova {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn dice_che_cosa_cambia() {
        let p = Prova::nuova("cartelle");
        p.metti("a/uguale.txt", "x");
        p.metti("b/uguale.txt", "x");
        p.metti("a/sotto/diverso.txt", "uno");
        p.metti("b/sotto/diverso.txt", "due");
        p.metti("a/solo/dentro.txt", "x");
        p.metti("b/altro.txt", "x");
        p.metti("a/.git/HEAD", "x");
        p.metti("a/misto", "x");
        p.metti("b/misto/x", "x");
        let s = |n: &str, s| (n.to_string(), s);
        assert_eq!(
            p.elenco(".git"),
            [
                s("altro.txt", Stato::SoloDx),
                s("misto", Stato::TipoDiverso),
                s("solo", Stato::SoloSx),
                s("sotto/diverso.txt", Stato::Diverso),
                s("uguale.txt", Stato::Uguale),
            ]
        );
        // Una cartella intera si copia con quello che contiene.
        scrivi::copia(&p.0.join("a/solo"), &p.0.join("b/solo")).unwrap();
        scrivi::copia(&p.0.join("a/sotto/diverso.txt"), &p.0.join("b/sotto/diverso.txt")).unwrap();
        let dopo = p.elenco(".git;misto;altro*");
        assert!(dopo.iter().all(|(_, s)| *s == Stato::Uguale), "{dopo:?}");
        // Un file non prende il posto di una cartella.
        assert!(scrivi::copia(&p.0.join("a/misto"), &p.0.join("b/misto")).is_err());
        assert!(p.0.join("b/misto/x").exists());
        // Una cartella dentro sé stessa no.
        assert!(scrivi::copia(&p.0.join("a"), &p.0.join("a/sotto/a")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn i_collegamenti_non_si_seguono() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let p = Prova::nuova("collegamenti");
        // Un collegamento alla cartella che lo contiene non deve girare all'infinito.
        symlink(".", p.0.join("a/giro")).unwrap();
        symlink(".", p.0.join("b/giro")).unwrap();
        assert_eq!(p.elenco(""), [("giro".to_string(), Stato::Uguale)]);
        // Salvando attraverso un collegamento, il collegamento resta.
        p.metti("a/vero", "1");
        symlink("vero", p.0.join("a/finto")).unwrap();
        fs::set_permissions(p.0.join("a/vero"), fs::Permissions::from_mode(0o640)).unwrap();
        scrivi::scrivi(&p.0.join("a/finto"), b"2").unwrap();
        assert!(fs::symlink_metadata(p.0.join("a/finto")).unwrap().is_symlink());
        assert_eq!(fs::read(p.0.join("a/vero")).unwrap(), b"2");
        let modo = fs::metadata(p.0.join("a/vero")).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o640);
        // Un file con due nomi resta uno solo.
        fs::hard_link(p.0.join("a/vero"), p.0.join("a/gemello")).unwrap();
        scrivi::scrivi(&p.0.join("a/gemello"), b"3").unwrap();
        assert_eq!(fs::read(p.0.join("a/vero")).unwrap(), b"3");
        // Un file di sola lettura non si scavalca.
        fs::set_permissions(p.0.join("a/vero"), fs::Permissions::from_mode(0o444)).unwrap();
        assert!(scrivi::scrivi(&p.0.join("a/vero"), b"4").is_err());
        assert_eq!(fs::read(p.0.join("a/vero")).unwrap(), b"3");
        // Nessun file provvisorio dimenticato.
        assert!(fs::read_dir(p.0.join("a")).unwrap().all(|f| {
            !f.unwrap().file_name().to_string_lossy().contains(".tmp")
        }));
    }

    #[test]
    fn salva_solo_se_nessuno_l_ha_toccato() {
        use crate::{Confronto, Documento, ErroreSalva, Lato, Opzioni};
        let p = Prova::nuova("salva");
        p.metti("a/f", "1\n");
        p.metti("b/f", "2\n");
        let apri = |n: &str| Documento::apri(&p.0.join(n)).unwrap();
        let mut c = Confronto::nuovo(apri("a/f"), apri("b/f"), Opzioni::default());
        c.copia(0, Lato::Sx).unwrap();
        p.metti("b/f", "scritto da altri\n");
        assert!(matches!(c.salva(Lato::Dx, false), Err(ErroreSalva::CambiatoSuDisco)));
        assert!(c.modificato(Lato::Dx));
        assert_eq!(fs::read(p.0.join("b/f")).unwrap(), b"scritto da altri\n");
        c.salva(Lato::Dx, true).unwrap();
        assert!(!c.modificato(Lato::Dx));
        assert_eq!(fs::read(p.0.join("b/f")).unwrap(), b"1\n");
    }

    #[test]
    fn i_nomi_esclusi() {
        let e = Esclusioni::leggi(".git; *.tmp ;~*;a*b*c");
        for si in [".git", "x.TMP", "~$doc", "abc", "a1b2c"] {
            assert!(e.vale(si), "{si}");
        }
        for no in [".gitignore", "tmp", "acb", "x"] {
            assert!(!e.vale(no), "{no}");
        }
    }
}
