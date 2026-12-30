//! La riga di comando: `--help`, `--version` e `--diff`, che scrive le differenze come testo.
//! Senza opzioni sono file o cartelle da aprire nella finestra.
//!
//! Quello che scrive `--diff` è sempre in inglese e nella stessa forma: lo leggono altri
//! programmi. Le scelte salvate dalla finestra non contano, solo le opzioni; valgono invece i
//! nomi esclusi delle cartelle.

use std::ffi::OsString;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::cartelle::{Avanzamento, Esclusioni, Ignora, Stato, confronta, stesso_contenuto};
use crate::lingua::con;
use crate::{Confronto, Documento, ErroreApri, Esito, Fine, Lato, Testo, impostazioni, t};

pub struct Risposta {
    pub testo: String,
    /// Come `diff`: 0 uguali, 1 diversi, 2 errore.
    pub codice: u8,
}

impl Risposta {
    /// Gli errori vanno su stderr.
    pub fn errore(&self) -> bool {
        self.codice == 2
    }
}

/// Le righe uguali attorno a ogni differenza.
const CONTESTO: usize = 3;

/// Che cosa scrivere al posto di aprire la finestra; `None` se sono file da confrontare.
pub fn risposta(argomenti: &[OsString]) -> Option<Risposta> {
    let prima = argomenti.first()?;
    let versione = concat!("Riscontro ", env!("CARGO_PKG_VERSION"));
    let aiuto = || format!("{versione}\n\n{}\n", t(Testo::Aiuto));
    let ignota = |o: &str| Risposta {
        testo: format!("{}\n\n{}", con(Testo::OpzioneIgnota, &[o]), aiuto()),
        codice: 2,
    };
    match &*prima.to_string_lossy() {
        "-h" | "--help" => return Some(Risposta { testo: aiuto(), codice: 0 }),
        "/?" if cfg!(windows) => return Some(Risposta { testo: aiuto(), codice: 0 }),
        "-V" | "--version" => return Some(Risposta { testo: format!("{versione}\n"), codice: 0 }),
        _ => {}
    }
    let mut diff = false;
    let mut ignora = Ignora::default();
    let mut file: Vec<PathBuf> = Vec::new();
    let mut sconosciuta = None;
    let mut solo_file = false;
    for a in argomenti {
        match &*a.to_string_lossy() {
            _ if solo_file => file.push(a.into()),
            "--" => solo_file = true,
            "--diff" => diff = true,
            "--ignore-eol" => ignora.a_capo = true,
            "--ignore-space" => ignora.testo.ignora_spazi = true,
            "--ignore-case" => ignora.testo.ignora_maiuscole = true,
            // Un file può anche chiamarsi `-x`.
            o if o.starts_with('-') && !Path::new(a).exists() => {
                sconosciuta.get_or_insert_with(|| o.to_string());
            }
            _ => file.push(a.into()),
        }
    }
    if !diff {
        // Senza `--diff` si apre la finestra, ma un'opzione non è un file.
        return prima.to_string_lossy().starts_with('-').then(|| match &sconosciuta {
            Some(o) => Some(ignota(o)),
            None if ignora != Ignora::default() => Some(ignota(&prima.to_string_lossy())),
            None => None,
        })?;
    }
    if let Some(o) = sconosciuta {
        return Some(ignota(&o));
    }
    let [a, b] = &file[..] else {
        return Some(Risposta { testo: format!("--diff: A B?\n\n{}", aiuto()), codice: 2 });
    };
    Some(differenze(a, b, ignora, &impostazioni::esclusioni()).unwrap_or_else(|e| Risposta {
        testo: format!("riscontro: {e}\n"),
        codice: 2,
    }))
}

fn differenze(a: &Path, b: &Path, ignora: Ignora, via: &Esclusioni) -> Result<Risposta, String> {
    for p in [a, b] {
        std::fs::metadata(p).map_err(|e| di(p, e))?;
    }
    match (a.is_dir(), b.is_dir()) {
        (true, true) => cartelle(a, b, ignora, via),
        (false, false) => file(a, b, ignora),
        _ => Err("cannot compare a file with a folder".into()),
    }
}

fn di(p: &Path, e: io::Error) -> String {
    format!("{}: {e}", p.display())
}

fn cartelle(a: &Path, b: &Path, ignora: Ignora, via: &Esclusioni) -> Result<Risposta, String> {
    let elenco = confronta(a, b, via, ignora, &Avanzamento::default()).map_err(|e| e.to_string())?;
    let mut testo = String::new();
    let (mut diversi, mut uguali, mut errori) = (0, 0, 0);
    for v in &elenco.voci {
        let stato = match &v.stato {
            Stato::Uguale | Stato::UgualeIgnorando => {
                uguali += 1;
                continue;
            }
            Stato::Diverso => "different",
            Stato::SoloSx => "only-left",
            Stato::SoloDx => "only-right",
            Stato::TipoDiverso => "type-differs",
            Stato::Errore(_) => "error",
        };
        diversi += 1;
        let barra = if v.cartella { "/" } else { "" };
        let _ = write!(testo, "{stato}\t{}{barra}", v.percorso.display());
        if let Stato::Errore(e) = &v.stato {
            errori += 1;
            let _ = write!(testo, "\t{e}");
        }
        testo.push('\n');
    }
    let _ = writeln!(testo, "# {diversi} listed, {uguali} same, {} names skipped", elenco.esclusi);
    // Se qualcosa non si legge non si può dire né uguali né diversi, ma l'elenco serve lo stesso.
    Ok(Risposta { testo, codice: if errori > 0 { 2 } else { u8::from(diversi > 0) } })
}

fn file(a: &Path, b: &Path, ignora: Ignora) -> Result<Risposta, String> {
    let (da, db) = match (Documento::apri(a), Documento::apri(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(ErroreApri::Io(e)), _) => return Err(di(a, e)),
        (_, Err(ErroreApri::Io(e))) => return Err(di(b, e)),
        _ => {
            let si = stesso_contenuto(a, b, &AtomicBool::new(false)).map_err(|e| e.to_string())?;
            let testo = if si { String::new() } else { "# not text: the bytes differ\n".into() };
            return Ok(Risposta { testo, codice: u8::from(!si) });
        }
    };
    let formati = [da.formato(), db.formato()];
    let codifica = da.codifica != db.codifica;
    let c = Confronto::nuovo(da, db, ignora.testo);
    let esito = c.esito();
    let righe = Lato::TUTTI.map(|l| &c.documento(l).righe);
    // Il formato conta anche dove il testo è uguale, a meno di ignorare proprio gli a capo.
    let fini = !ignora.a_capo && {
        let affiancate = c.affiancate();
        affiancate.iter().filter(|r| r.blocco.is_none()).any(|r| match r.righe {
            [Some(x), Some(y)] => righe[0][x].fine != righe[1][y].fine,
            _ => false,
        })
    };
    let mut testo = String::new();
    if codifica || fini {
        let _ = writeln!(testo, "# encoding or line endings differ: {} | {}", formati[0], formati[1]);
    }
    if let Esito::Differenze(_) = esito {
        let _ = write!(testo, "--- {}\n+++ {}\n", a.display(), b.display());
        unite(&c, &mut testo);
    }
    Ok(Risposta { codice: u8::from(!testo.is_empty()), testo })
}

/// Le differenze nel formato unificato di `diff -u`.
fn unite(c: &Confronto, testo: &mut String) {
    let [sx, dx] = Lato::TUTTI.map(|l| &c.documento(l).righe);
    let scrivi = |testo: &mut String, segno: char, r: &crate::Riga| {
        let _ = writeln!(testo, "{segno}{}", r.testo);
        if r.fine == Fine::Niente {
            testo.push_str("\\ No newline at end of file\n");
        }
    };
    let blocchi = c.blocchi();
    let mut i = 0;
    while i < blocchi.len() {
        // Le differenze vicine stanno nello stesso pezzo.
        let mut j = i;
        while j + 1 < blocchi.len()
            && blocchi[j + 1].righe[0].start - blocchi[j].righe[0].end <= CONTESTO * 2
        {
            j += 1;
        }
        let prima = blocchi[i].righe[0].start.min(CONTESTO);
        let dopo = (sx.len() - blocchi[j].righe[0].end).min(CONTESTO);
        let campo = |n: usize| {
            let (da, a) = (blocchi[i].righe[n].start - prima, blocchi[j].righe[n].end + dopo);
            // Un pezzo vuoto si indica con la riga che gli sta prima.
            let inizio = if a == da { da } else { da + 1 };
            format!("{inizio},{}", a - da)
        };
        let _ = writeln!(testo, "@@ -{} +{} @@", campo(0), campo(1));
        let mut qui = blocchi[i].righe[0].start - prima;
        for b in &blocchi[i..=j] {
            sx[qui..b.righe[0].start].iter().for_each(|r| scrivi(testo, ' ', r));
            sx[b.righe[0].clone()].iter().for_each(|r| scrivi(testo, '-', r));
            dx[b.righe[1].clone()].iter().for_each(|r| scrivi(testo, '+', r));
            qui = b.righe[0].end;
        }
        sx[qui..qui + dopo].iter().for_each(|r| scrivi(testo, ' ', r));
        i = j + 1;
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::fs;

    fn r(a: &[&str]) -> Option<(String, u8)> {
        risposta(&a.iter().map(OsString::from).collect::<Vec<_>>()).map(|r| (r.testo, r.codice))
    }

    struct Prova(PathBuf);
    impl Prova {
        fn nuova(nome: &str) -> Self {
            let p = std::env::temp_dir().join(format!("riscontro-riga-{nome}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Prova(p)
        }
        fn metti(&self, nome: &str, cosa: &str) -> String {
            let p = self.0.join(nome);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, cosa).unwrap();
            p.to_str().unwrap().into()
        }
    }
    impl Drop for Prova {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn le_opzioni_non_sono_file() {
        assert!(r(&[]).is_none());
        assert!(r(&["a.txt", "b.txt"]).is_none());
        let (testo, codice) = r(&["--help"]).unwrap();
        assert!(testo.contains("--diff") && codice == 0);
        assert_eq!(r(&["-V"]).unwrap().1, 0);
        for a in [&["--boh"][..], &["--diff", "--boh", "a", "b"], &["--diff", "a"], &["--ignore-eol", "a"]] {
            assert_eq!(r(a).unwrap().1, 2, "{a:?}");
        }
        assert_eq!(r(&["--diff", "non-c-e", "nemmeno"]).unwrap().1, 2);
    }

    #[test]
    fn scrive_le_differenze_dei_file() {
        let p = Prova::nuova("file");
        let righe = |via: &[(usize, &str)]| -> String {
            (1..=30)
                .map(|n| via.iter().find(|v| v.0 == n).map_or(format!("r{n}\n"), |v| v.1.into()))
                .collect()
        };
        let a = p.metti("a", &righe(&[]));
        let b = p.metti("b", &righe(&[(2, ""), (10, "R10\n"), (30, "r30")]));
        let (testo, codice) = r(&["--diff", &a, &b]).unwrap();
        assert_eq!(codice, 1);
        let attesa = format!(
            "# encoding or line endings differ: {} | {}\n--- {a}\n+++ {b}\n\
             @@ -1,5 +1,4 @@\n r1\n-r2\n r3\n r4\n r5\n\
             @@ -7,7 +6,7 @@\n r7\n r8\n r9\n-r10\n+R10\n r11\n r12\n r13\n",
            Documento::apri(Path::new(&a)).unwrap().formato(),
            Documento::apri(Path::new(&b)).unwrap().formato(),
        );
        assert_eq!(testo, attesa);
        assert_eq!(r(&["--diff", &a, &a]).unwrap(), (String::new(), 0));
        // Un file vuoto, e gli a capo.
        let vuoto = p.metti("vuoto", "");
        let uno = p.metti("uno", "x\n");
        assert!(r(&["--diff", &vuoto, &uno]).unwrap().0.contains("@@ -0,0 +1,1 @@\n+x\n"));
        let crlf = p.metti("crlf", "x\r\n");
        assert_eq!(r(&["--diff", &uno, &crlf]).unwrap().1, 1);
        assert_eq!(r(&["--diff", "--ignore-eol", &uno, &crlf]).unwrap(), (String::new(), 0));
        let grande = p.metti("grande", " X\n");
        assert_eq!(r(&["--diff", &uno, &grande, "--ignore-case"]).unwrap().1, 1);
        let tutte = r(&["--diff", &uno, &grande, "--ignore-case", "--ignore-space"]);
        assert_eq!(tutte.unwrap(), (String::new(), 0));
    }

    #[test]
    fn scrive_le_differenze_delle_cartelle() {
        let p = Prova::nuova("cartelle");
        for (nome, cosa) in [("a/x", "1\n"), ("b/x", "2\n"), ("a/y", "1\n"), ("b/y", "1\n"), ("b/z/k", "")] {
            p.metti(nome, cosa);
        }
        let [a, b] = ["a", "b"].map(|n| p.0.join(n).to_str().unwrap().to_string());
        let (testo, codice) = r(&["--diff", &a, &b]).unwrap();
        assert!(testo.starts_with("different\tx\nonly-right\tz/\n# 2 listed, 1 same,"), "{testo}");
        assert_eq!(codice, 1);
        assert_eq!(r(&["--diff", &a, &a]).unwrap().1, 0);
        assert_eq!(r(&["--diff", &a, &format!("{b}/x")]).unwrap().1, 2);
    }
}
