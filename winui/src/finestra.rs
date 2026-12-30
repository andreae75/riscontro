//! La finestra: all'inizio si scelgono i due file o le due cartelle, poi c'è il confronto.
//!
//! WinUI non fa scorrere un elenco da programma: si disegnano solo le righe che si vedono, e
//! rotella, tasti e mappa a sinistra cambiano la prima. Si scrive una riga alla volta.

use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use riscontro_nucleo::cartelle::{Avanzamento, Elenco, Stato, Voce, confronta, stesso_contenuto};
use riscontro_nucleo::lingua::{TASTI, con, n_differenze, posizione, riassunto};
use riscontro_nucleo::sintassi::{Colori, Pittore, Tratti};
use riscontro_nucleo::{
    Codifica, Documento, ErroreApri, ErroreSalva, Esito, Lato, Opzioni, Serie, Testo, impostazioni, parole, t,
};
use windows_reactor::*;

use crate::elenco::{self, Cartelle, Copiati};
use crate::foglio::{Foglio, pezzi};
use crate::sistema::{self, Comando, Modo};

// Le misure, in pixel di WinUI.
const RIGA: f64 = 22.0;
/// La riga dove si scrive: il campo di WinUI non sta in una riga normale.
const RIGA_SCRITTA: f64 = 32.0;
/// Il primo argomento quando a lanciarci è l'elenco delle cartelle (vedi `apri_serie`).
pub const SERIE: &str = "--serie";

const BARRA: f64 = 48.0;
const TESTA: f64 = 34.0;
const STATO: f64 = 40.0;
/// Nelle cartelle le scelte sono quattro e stanno su una riga loro.
const SCELTE: f64 = 36.0;
const MAPPA: f64 = 18.0;
const FRECCE: f64 = 64.0;

const NIENTE: Color = Color::argb(0, 0, 0, 0);
const DIVERSA: Color = Color::argb(40, 224, 120, 40);
const DIVERSA_SCELTA: Color = Color::argb(84, 224, 120, 40);
const PAROLA: Color = Color::argb(128, 224, 92, 26);
const VUOTO: Color = Color::argb(44, 128, 128, 128);
const SEGNO: Color = Color::argb(230, 209, 97, 41);
const GRIGIO: Color = Color::argb(255, 128, 128, 128);

/// Quello che un altro thread consegna una volta sola.
type Pacco<T> = Arc<Mutex<Option<T>>>;

fn pacco<T>(x: T) -> Pacco<T> {
    Arc::new(Mutex::new(Some(x)))
}

fn scarta<T>(p: &Pacco<T>) -> Option<T> {
    p.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Che cosa si guarda.
enum Contenuto {
    Inizio,
    Apro,
    Testo(Box<Foglio>),
    Cartelle(Box<Cartelle>),
    /// Due file che non sono testo, e com'è finito il confronto.
    Altro([PathBuf; 2], String),
}

/// Com'è andata l'apertura.
enum Aperto {
    Contenuto(Contenuto),
    /// Non si può: si torna all'inizio e si dice perché.
    No(String),
}

/// Che cosa fare dopo una domanda sulle modifiche.
#[derive(Clone)]
enum Dopo {
    Niente,
    Chiudi,
    Ricarica,
    Apri(PathBuf, PathBuf),
    /// Al prossimo file diverso delle due cartelle, o a quello prima.
    Passa(bool),
}

type Lavori = Vec<(PathBuf, bool)>;

enum Domanda {
    Salvare(Dopo),
    /// Un altro programma ha cambiato il file di questa parte.
    Cambiato(Lato, Dopo),
    Sovrascrivi(Lato, Lavori),
    SenzaCestino(Lato, Lavori),
    Errore(&'static str, String),
}

#[derive(Clone)]
enum Messaggio {
    /// Dalla tastiera, dalla rotella o da Windows; vuoto se l'ascolto è finito.
    Comandi(Vec<Comando>),
    Clic(Comando),
    Pronta,
    Misura(WindowSize),
    Tema(ColorScheme),
    /// I colori pronti; vuoto se il canale è chiuso.
    Colori(Pacco<Vec<Colori>>),
    /// L'ingranaggio: apre Plancia alla pagina di Riscontro.
    Impostazioni,
    Campo(usize, String),
    Sfoglia(usize, bool),
    Scelto(usize, Option<PathBuf>),
    Scambia,
    Confronta,
    Aperto(u64, Pacco<Aperto>),
    Elenco(u64, Pacco<Result<Elenco, String>>),
    /// Il conto dei file guardati va riletto.
    Conta(u64),
    Copiati(Lato, Pacco<Copiati>),
    /// Un clic su una riga di un file.
    Riga(Lato, usize),
    /// Un clic su una riga dell'elenco delle cartelle.
    Voce(usize),
    /// Una freccia fra le colonne.
    Freccia(usize, Lato),
    Mappa(f64),
    TuttoDa(Lato),
    Scritto(Lato, usize, String),
    Fuoco(u8),
    IgnoraACapo(bool),
    IgnoraSpazi(bool),
    IgnoraMaiuscole(bool),
    MostraUguali(bool),
    Rilasciato(DroppedData),
    Risposta(u64, ContentDialogResult),
}

struct Riscontro {
    contenuto: Contenuto,
    campi: [String; 2],
    /// Quale campo riempie il prossimo file trascinato.
    prossimo: usize,
    avviso: String,
    opzioni: Opzioni,
    /// Se i file vengono da due cartelle: gli altri da guardare.
    serie: Option<Serie>,
    /// Si sta passando a un altro file, in avanti o indietro.
    arrivo: Option<bool>,
    /// Cambia a ogni confronto: quello che arriva da uno vecchio si butta.
    numero: u64,
    domande: VecDeque<(u64, Domanda)>,
    contate: u64,
    area: (f64, f64),
    /// Gli scatti di rotella non ancora usati (i touchpad ne mandano di piccoli).
    rotella: [i32; 2],
    ultimo_clic: Option<(usize, Instant)>,
    campo: ElementRef<TextBox>,
    comandi: Arc<Mutex<mpsc::Receiver<Comando>>>,
    /// I colori del codice: la scelta sta in Plancia.
    colora: bool,
    scuro: bool,
    pittore: Pittore,
    colori: Arc<Mutex<mpsc::Receiver<Colori>>>,
    /// La versione dell'ultima richiesta di colori: quelli delle precedenti si buttano.
    chiesti: u64,
    /// Si è deciso di chiudere.
    esco: bool,
    /// Si chiude appena finita la copia in corso.
    esco_dopo: bool,
}

/// Legge i due file, o prepara le due cartelle. Gira su un altro thread.
fn carica(mut a: PathBuf, mut b: PathBuf, o: Opzioni, quante: usize) -> Aperto {
    // Un file contro una cartella: si prende il file con lo stesso nome lì dentro.
    let originali = (a.clone(), b.clone());
    for (cartella, file) in [(&mut a, originali.1), (&mut b, originali.0)] {
        if cartella.is_dir() && file.is_file() {
            match file.file_name().map(|n| cartella.join(n)).filter(|p| p.is_file()) {
                Some(p) => *cartella = p,
                None => return Aperto::No(t(Testo::FileECartella).into()),
            }
        }
    }
    if a.is_dir() && b.is_dir() {
        return Aperto::Contenuto(Contenuto::Cartelle(Box::new(Cartelle::nuove(a, b, quante))));
    }
    let (ca, cb) = (a.exists(), b.exists());
    if !ca && !cb {
        return Aperto::No(con(Testo::NonEsiste, &[&a.to_string_lossy()]));
    }
    let leggi = |p: &Path, c_e: bool| {
        if c_e { Documento::apri(p) } else { Ok(Documento::vuoto(p, Codifica::Utf8)) }
    };
    let non_si_apre =
        |p: &Path, e| Aperto::No(format!("{}: {} ({e})", t(Testo::NonSiApre), p.display()));
    match (leggi(&a, ca), leggi(&b, cb)) {
        (Ok(mut da), Ok(mut db)) => {
            // Il file che nascerà prende la codifica dell'altro.
            if !ca {
                da.codifica = db.codifica;
            }
            if !cb {
                db.codifica = da.codifica;
            }
            Aperto::Contenuto(Contenuto::Testo(Box::new(Foglio::nuovo(da, db, o, quante))))
        }
        (Err(ErroreApri::Io(e)), _) => non_si_apre(&a, e),
        (_, Err(ErroreApri::Io(e))) => non_si_apre(&b, e),
        _ => {
            let esito = match stesso_contenuto(&a, &b, &AtomicBool::new(false)) {
                Ok(true) => t(Testo::BinariUguali).into(),
                Ok(false) => t(Testo::BinariDiversi).into(),
                Err(e) => format!("{}: {e}", t(Testo::NonSiApre)),
            };
            Aperto::Contenuto(Contenuto::Altro([a, b], esito))
        }
    }
}

fn nome(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

fn nome_stato(s: &Stato) -> String {
    let testo = match s {
        Stato::Uguale => Testo::StatoUguale,
        Stato::UgualeIgnorando => Testo::StatoIgnorando,
        Stato::Diverso => Testo::StatoDiverso,
        Stato::SoloSx => Testo::StatoSoloSx,
        Stato::SoloDx => Testo::StatoSoloDx,
        Stato::TipoDiverso => Testo::StatoTipo,
        Stato::Errore(e) => return format!("{}: {e}", t(Testo::StatoErrore)),
    };
    t(testo).into()
}

fn misura(byte: u64) -> String {
    let mut n = byte as f64;
    let mut unita = "B";
    for u in ["KB", "MB", "GB", "TB"] {
        if n < 1024.0 {
            break;
        }
        n /= 1024.0;
        unita = u;
    }
    if unita == "B" { format!("{byte} B") } else { format!("{n:.1} {unita}") }
}

fn dettagli(v: &Voce, lato: Lato) -> String {
    let misura = v.misure[lato.i()].map(misura);
    let data = v.date[lato.i()].and_then(sistema::data);
    [misura, data].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Il titolo della domanda prima di sovrascrivere.
fn sovrascrivere(lavori: &Lavori) -> String {
    let sopra: Vec<_> = lavori.iter().filter(|l| l.1).collect();
    let cosa = match &sopra[..] {
        [(p, _)] => p.display().to_string(),
        v => con(Testo::NFile, &[&v.len().to_string()]),
    };
    con(Testo::SovrascrivereTitolo, &[&cosa])
}

impl Riscontro {
    fn alta(&self) -> f64 {
        (self.area.1 - BARRA - TESTA - self.fondo()).max(RIGA * 3.0)
    }

    fn fondo(&self) -> f64 {
        if matches!(self.contenuto, Contenuto::Cartelle(_)) { STATO + SCELTE } else { STATO }
    }

    /// Quante righe ci stanno, lasciando il posto a quella più alta dove si scrive.
    fn quante(&self) -> usize {
        ((self.alta() - (RIGA_SCRITTA - RIGA)) / RIGA) as usize
    }

    fn chiedi(&mut self, d: Domanda) {
        self.contate += 1;
        self.domande.push_back((self.contate, d));
    }

    fn da_salvare(&self) -> bool {
        matches!(&self.contenuto, Contenuto::Testo(f) if f.da_salvare())
    }

    fn copio(&self) -> bool {
        matches!(&self.contenuto, Contenuto::Cartelle(c) if c.copio)
    }

    /// Dice a `sistema` quali tasti prendere, e se alla chiusura c'è da chiedere.
    fn segnala(&self) {
        let modo = match &self.contenuto {
            _ if !self.domande.is_empty() => Modo::Domanda,
            Contenuto::Testo(f) if f.scrivo.is_some() => Modo::Scrivo,
            Contenuto::Testo(_) | Contenuto::Cartelle(_) => Modo::Righe,
            Contenuto::Altro(..) if self.serie.is_some() => Modo::Righe,
            _ => Modo::Campi,
        };
        sistema::stato(modo, !self.esco && (self.da_salvare() || self.copio()));
    }

    // I colori del codice.

    /// Se il testo è cambiato chiede i colori nuovi.
    fn chiedi_colori(&mut self) {
        let Contenuto::Testo(f) = &mut self.contenuto else { return };
        if !self.colora || !std::mem::take(&mut f.testo_nuovo) {
            return;
        }
        self.chiesti += 1;
        for lato in Lato::TUTTI {
            let d = f.c.documento(lato);
            let righe = d.righe.iter().map(|r| r.testo.clone()).collect();
            self.pittore.colora(lato, self.chiesti, &d.percorso, righe);
        }
    }

    /// La scelta si rilegge quando la finestra torna davanti.
    fn rileggi_scelte(&mut self) {
        let si = impostazioni::colora_codice();
        if si == self.colora {
            return;
        }
        self.colora = si;
        if let Contenuto::Testo(f) = &mut self.contenuto {
            f.testo_nuovo = true;
            if !si {
                // Quelli ancora in arrivo non valgono più.
                self.chiesti += 1;
                for l in Lato::TUTTI {
                    f.colori(l, Vec::new());
                }
            }
        }
    }

    fn aspetta_colori(contesto: &ComponentContext<Self>, colori: &Arc<Mutex<mpsc::Receiver<Colori>>>) {
        let colori = colori.clone();
        contesto.spawn_background(move |_| {
            let mut pronti = Vec::new();
            if let Ok(rx) = colori.lock()
                && let Ok(primo) = rx.recv()
            {
                pronti.push(primo);
                pronti.extend(rx.try_iter());
            }
            Messaggio::Colori(pacco(pronti))
        });
    }

    // Aprire, ricaricare, chiudere.

    fn apri(&mut self, a: PathBuf, b: PathBuf, contesto: &ComponentContext<Self>) {
        self.serie = None;
        self.arrivo = None;
        self.apri_questi(a, b, contesto);
    }

    fn apri_questi(&mut self, a: PathBuf, b: PathBuf, contesto: &ComponentContext<Self>) {
        self.ferma();
        self.avviso.clear();
        self.campi = [&a, &b].map(|p| p.to_string_lossy().into_owned());
        self.numero += 1;
        self.contenuto = Contenuto::Apro;
        let (numero, o, quante) = (self.numero, self.opzioni, self.quante());
        contesto.spawn_background(move |_| {
            Messaggio::Aperto(numero, pacco(carica(a, b, o, quante)))
        });
    }

    fn ferma(&self) {
        if let Contenuto::Cartelle(c) = &self.contenuto
            && let Some(l) = &c.lavoro
        {
            l.ferma.store(true, Ordering::Relaxed);
        }
    }

    fn dai_campi(&mut self, contesto: &ComponentContext<Self>) {
        // Esplora file copia i percorsi fra virgolette.
        let [a, b] = self.campi.each_ref().map(|c| PathBuf::from(c.trim().trim_matches('"')));
        if a.as_os_str().is_empty() || b.as_os_str().is_empty() {
            self.avviso = t(Testo::Trascina).into();
        } else if let Some(p) = [&a, &b].into_iter().find(|p| !p.exists()) {
            // Qui un nome che non esiste è quasi certamente un errore di battitura.
            self.avviso = con(Testo::NonEsiste, &[&p.to_string_lossy()]);
        } else {
            self.apri(a, b, contesto);
        }
    }

    /// Prima di lasciare il confronto: salvare?
    fn lascia(&mut self, poi: Dopo, contesto: &ComponentContext<Self>) {
        if let Contenuto::Testo(f) = &mut self.contenuto {
            f.finisci();
        }
        if !self.domande.is_empty() {
            return;
        }
        if self.da_salvare() {
            self.chiedi(Domanda::Salvare(poi));
        } else {
            self.fai(poi, contesto);
        }
    }

    fn fai(&mut self, dopo: Dopo, contesto: &ComponentContext<Self>) {
        match dopo {
            Dopo::Niente => {}
            // Una copia a metà si lascia finire.
            Dopo::Chiudi if self.copio() => self.esco_dopo = true,
            Dopo::Chiudi => {
                self.ferma();
                self.esco = true;
                self.segnala();
                sistema::chiudi();
            }
            _ if self.copio() => {}
            Dopo::Apri(a, b) => self.apri(a, b, contesto),
            Dopo::Passa(avanti) => {
                let Some(s) = self.serie.as_mut().filter(|s| s.ce_n_e(avanti)) else { return };
                s.passa(avanti);
                // Chi ha aperto questa finestra (vedi `apri_voce`) lo riguarderà.
                let _ = writeln!(std::io::stdout(), "{}", s.voce().display());
                let [a, b] = s.file();
                self.arrivo = Some(avanti);
                self.apri_questi(a, b, contesto);
            }
            Dopo::Ricarica => {
                let [a, b] = match &self.contenuto {
                    Contenuto::Inizio | Contenuto::Apro => return,
                    Contenuto::Testo(f) => Lato::TUTTI.map(|l| f.c.documento(l).percorso.clone()),
                    Contenuto::Altro(p, _) => p.clone(),
                    Contenuto::Cartelle(_) => return self.confronta_cartelle(contesto),
                };
                self.apri_questi(a, b, contesto);
            }
        }
    }

    // Salvare.

    fn salva(&mut self, poi: Dopo, contesto: &ComponentContext<Self>) {
        if let Contenuto::Testo(f) = &mut self.contenuto {
            f.finisci();
        }
        for lato in Lato::TUTTI {
            self.salva_lato(lato, false, &poi);
        }
        self.dopo_salvato(poi, contesto);
    }

    /// Va avanti solo se è stato salvato tutto e non c'è altro da chiedere.
    fn dopo_salvato(&mut self, poi: Dopo, contesto: &ComponentContext<Self>) {
        if self.domande.is_empty() && !self.da_salvare() {
            self.fai(poi, contesto);
        }
    }

    fn salva_lato(&mut self, lato: Lato, forza: bool, poi: &Dopo) {
        let Contenuto::Testo(f) = &mut self.contenuto else { return };
        if !f.c.modificato(lato) {
            return;
        }
        let Err(e) = f.c.salva(lato, forza) else { return };
        let d = f.c.documento(lato);
        let perche = match e {
            ErroreSalva::CambiatoSuDisco if !forza => {
                return self.chiedi(Domanda::Cambiato(lato, poi.clone()));
            }
            ErroreSalva::CambiatoSuDisco => t(Testo::CambiatoSuDisco).into(),
            ErroreSalva::NonScrivibile(k) => {
                con(Testo::NonScrivibile, &[d.codifica.nome(), &k.to_string()])
            }
            ErroreSalva::Io(e) => e.to_string(),
        };
        let testo = format!("{}\n{perche}", d.percorso.display());
        self.chiedi(Domanda::Errore(t(Testo::NonSalvato), testo));
    }

    // Le cartelle.

    fn confronta_cartelle(&mut self, contesto: &ComponentContext<Self>) {
        self.ferma();
        let Contenuto::Cartelle(c) = &mut self.contenuto else { return };
        self.numero += 1;
        let numero = self.numero;
        let lavoro = Arc::new(Avanzamento::default());
        c.lavoro = Some(lavoro.clone());
        c.riempi(Elenco { voci: Vec::new(), esclusi: 0 });
        let [sx, dx] = c.cartelle.clone();
        let ignora = c.ignora;
        contesto.spawn_background(move |_| {
            let esito = confronta(&sx, &dx, &impostazioni::esclusioni(), ignora, &lavoro);
            Messaggio::Elenco(numero, pacco(esito.map_err(|e| e.to_string())))
        });
        Self::conta(numero, contesto);
    }

    fn conta(numero: u64, contesto: &ComponentContext<Self>) {
        contesto.spawn_background(move |_| {
            std::thread::sleep(Duration::from_millis(200));
            Messaggio::Conta(numero)
        });
    }

    fn copia_voci(&mut self, da: Lato, contesto: &ComponentContext<Self>) {
        let Contenuto::Cartelle(c) = &self.contenuto else { return };
        if c.copio || c.lavoro.is_some() {
            return;
        }
        let lavori = c.da_copiare(da);
        if lavori.iter().any(|l| l.1) {
            self.chiedi(Domanda::Sovrascrivi(da, lavori));
        } else if !lavori.is_empty() {
            self.avvia_copia(da, lavori, true, contesto);
        }
    }

    fn avvia_copia(&mut self, da: Lato, lavori: Lavori, cestino: bool, contesto: &ComponentContext<Self>) {
        let Contenuto::Cartelle(c) = &mut self.contenuto else { return };
        c.copio = true;
        let (mia, sua) = (c.cartelle[da.i()].clone(), c.cartelle[da.altro().i()].clone());
        contesto.spawn_background(move |_| {
            Messaggio::Copiati(da, pacco(elenco::copia(&mia, &sua, lavori, cestino)))
        });
    }

    fn copiati(&mut self, da: Lato, esito: Copiati, contesto: &ComponentContext<Self>) {
        let Contenuto::Cartelle(c) = &mut self.contenuto else { return };
        c.copio = false;
        c.riguarda(esito.fatti.iter(), true);
        c.riguarda(esito.errori.iter().map(|e| &e.0), false);
        if !esito.errori.is_empty() {
            const MOSTRATI: usize = 10;
            let mut righe: Vec<String> = esito
                .errori
                .iter()
                .take(MOSTRATI)
                .map(|(p, e)| format!("{}: {e}", p.display()))
                .collect();
            if let resto @ 1.. = esito.errori.len().saturating_sub(MOSTRATI) {
                righe.push(format!("… +{resto}"));
            }
            self.chiedi(Domanda::Errore(t(Testo::NonCopiato), righe.join("\n")));
        }
        if !esito.senza.is_empty() {
            // Per esempio su un disco di rete: si chiede di nuovo, dicendo che non si torna indietro.
            self.chiedi(Domanda::SenzaCestino(da, esito.senza));
        }
        if self.esco_dopo {
            self.esco_dopo = false;
            if self.domande.is_empty() {
                self.fai(Dopo::Chiudi, contesto);
            }
        }
    }

    /// Un altro Riscontro, vuoto o su due file.
    fn altra_finestra(&mut self, file: &[PathBuf]) {
        let esito = std::env::current_exe()
            .and_then(|p| Command::new(p).args(file).spawn());
        if let Err(e) = esito {
            self.chiedi(Domanda::Errore(t(Testo::NonSiApre), e.to_string()));
        }
    }

    /// Un altro Riscontro su un file dell'elenco. Gli altri file li riceve dall'ingresso, e
    /// sull'uscita scrive a quali passa.
    fn apri_serie(serie: &Serie, visti: Arc<Mutex<BTreeSet<PathBuf>>>) -> std::io::Result<()> {
        let Some(testo) = serie.scrivi() else {
            // Un nome che non è Unicode: si apre da solo.
            return Command::new(std::env::current_exe()?).args(serie.file()).spawn().map(|_| ());
        };
        let mut altro = Command::new(std::env::current_exe()?)
            .arg(SERIE)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (ingresso, uscita) = (altro.stdin.take(), altro.stdout.take());
        // Su un thread: l'elenco può essere lungo, e l'altro lo legge quando è pronto.
        std::thread::spawn(move || {
            if let Some(mut i) = ingresso {
                let _ = i.write_all(testo.as_bytes());
            }
            let Some(uscita) = uscita else { return };
            for riga in BufReader::new(uscita).lines().map_while(Result::ok) {
                visti.lock().unwrap_or_else(|e| e.into_inner()).insert(riga.into());
            }
        });
        Ok(())
    }

    fn apri_voce(&mut self) {
        if let Contenuto::Cartelle(c) = &mut self.contenuto
            && let Some(serie) = c.apri()
        {
            let visti = c.aperti.clone();
            if let Err(e) = Self::apri_serie(&serie, visti) {
                self.chiedi(Domanda::Errore(t(Testo::NonSiApre), e.to_string()));
            }
        }
    }

    // I comandi.

    fn rilasciati(&mut self, file: Vec<PathBuf>, contesto: &ComponentContext<Self>) {
        // Due insieme si confrontano subito; uno alla volta riempiono prima un campo e poi l'altro.
        match &file[..] {
            [] => {}
            [a, b, ..] => self.lascia(Dopo::Apri(a.clone(), b.clone()), contesto),
            [p] => {
                if matches!(self.contenuto, Contenuto::Inizio) {
                    self.campi[self.prossimo] = p.to_string_lossy().into_owned();
                    self.prossimo = 1 - self.prossimo;
                }
            }
        }
    }

    fn rotella(&mut self, scatto: i32, di_lato: bool) {
        // Uno scatto intero vale 120: tre righe, o dodici caratteri.
        let i = di_lato as usize;
        let passo = if di_lato { 10 } else { 40 };
        self.rotella[i] += scatto;
        let di = -(self.rotella[i] / passo) as isize;
        self.rotella[i] %= passo;
        match &mut self.contenuto {
            Contenuto::Testo(f) if di_lato => f.di_lato(di),
            Contenuto::Testo(f) => f.scorri(di),
            Contenuto::Cartelle(c) if !di_lato => c.scorri(di),
            _ => {}
        }
    }

    fn comando(&mut self, c: Comando, contesto: &ComponentContext<Self>) {
        match c {
            Comando::Rotella(scatto, di_lato) => return self.rotella(scatto, di_lato),
            Comando::Rilasciati(file) => return self.rilasciati(file, contesto),
            Comando::Chiudi => return self.lascia(Dopo::Chiudi, contesto),
            Comando::Attivata => {
                self.rileggi_scelte();
                if let Contenuto::Cartelle(c) = &mut self.contenuto
                    && c.lavoro.is_none()
                    && !c.copio
                {
                    c.riguarda_aperti();
                }
                return;
            }
            // Un tasto arrivato mentre si apriva una domanda.
            _ if !self.domande.is_empty() => return,
            Comando::Nuovo => return self.altra_finestra(&[]),
            Comando::Salva => return self.salva(Dopo::Niente, contesto),
            Comando::Ricarica => return self.lascia(Dopo::Ricarica, contesto),
            Comando::Successiva | Comando::Precedente
                if matches!(self.contenuto, Contenuto::Testo(_) | Contenuto::Altro(..)) =>
            {
                let avanti = c == Comando::Successiva;
                let mossa = match &mut self.contenuto {
                    Contenuto::Testo(f) => f.muovi(avanti),
                    _ => false,
                };
                // Finite le differenze di questo file si passa al prossimo.
                if !mossa && self.serie.as_ref().is_some_and(|s| s.ce_n_e(avanti)) {
                    self.lascia(Dopo::Passa(avanti), contesto);
                }
                return;
            }
            _ => {}
        }
        match &mut self.contenuto {
            Contenuto::Testo(f) => {
                let (lato, riga) = f.cursore;
                let pagina = f.quante.saturating_sub(1).max(1);
                match c {
                    Comando::Su => f.vai(lato, riga.saturating_sub(1)),
                    Comando::Giu => f.vai(lato, riga + 1),
                    Comando::PaginaSu => f.vai(lato, riga.saturating_sub(pagina)),
                    Comando::PaginaGiu => f.vai(lato, riga + pagina),
                    Comando::Inizio => f.vai(lato, 0),
                    Comando::Fine => f.vai(lato, usize::MAX),
                    Comando::Sinistra => f.vai(Lato::Sx, riga),
                    Comando::Destra => f.vai(Lato::Dx, riga),
                    Comando::Invio if f.scrivo.is_some() => f.finisci(),
                    Comando::Invio | Comando::Modifica => {
                        f.comincia();
                        Self::fuoco(8, contesto);
                    }
                    Comando::Aggiungi => {
                        f.aggiungi();
                        Self::fuoco(8, contesto);
                    }
                    Comando::Esci => f.rinuncia(),
                    Comando::Togli => f.togli(),
                    Comando::CopiaDx => f.copia(None, Lato::Sx),
                    Comando::CopiaSx => f.copia(None, Lato::Dx),
                    Comando::Annulla => {
                        f.finisci();
                        f.annulla();
                    }
                    Comando::Ripeti => {
                        f.finisci();
                        f.ripeti();
                    }
                    _ => {}
                }
            }
            Contenuto::Cartelle(e) => {
                let pagina = e.quante.saturating_sub(1).max(1);
                let riga = match c {
                    Comando::Su => e.cursore.saturating_sub(1),
                    Comando::Giu => e.cursore + 1,
                    Comando::PaginaSu => e.cursore.saturating_sub(pagina),
                    Comando::PaginaGiu => e.cursore + pagina,
                    Comando::Inizio => 0,
                    Comando::Fine => usize::MAX,
                    Comando::TuttoScelto => return e.scegli_tutto(),
                    Comando::Invio => return self.apri_voce(),
                    Comando::CopiaDx => return self.copia_voci(Lato::Sx, contesto),
                    Comando::CopiaSx => return self.copia_voci(Lato::Dx, contesto),
                    Comando::Successiva | Comando::Precedente => {
                        if let Some(r) = e.diversa(c == Comando::Successiva) {
                            e.scegli(r, false, false);
                        }
                        return;
                    }
                    _ => return,
                };
                e.scegli(riga, false, sistema::ctrl_maiusc().1);
            }
            _ => {}
        }
    }

    /// Mette il cursore nel campo appena nato: esiste solo dopo il prossimo disegno.
    fn fuoco(tentativi: u8, contesto: &ComponentContext<Self>) {
        contesto.spawn_background(move |_| {
            std::thread::sleep(Duration::from_millis(30));
            Messaggio::Fuoco(tentativi)
        });
    }

    fn aspetta(contesto: &ComponentContext<Self>, comandi: &Arc<Mutex<mpsc::Receiver<Comando>>>) {
        let comandi = comandi.clone();
        contesto.spawn_background(move |_| {
            let mut pronti = Vec::new();
            if let Ok(rx) = comandi.lock()
                && let Ok(primo) = rx.recv()
            {
                pronti.push(primo);
                pronti.extend(rx.try_iter());
            }
            Messaggio::Comandi(pronti)
        });
    }

    fn opzioni_cambiate(&mut self, contesto: &ComponentContext<Self>) {
        impostazioni::ricorda_opzioni(self.opzioni);
        if let Contenuto::Cartelle(c) = &mut self.contenuto {
            c.ignora.testo = self.opzioni;
            // I file vanno riletti.
            self.confronta_cartelle(contesto);
            return;
        }
        if let Contenuto::Testo(f) = &mut self.contenuto {
            f.opzioni(self.opzioni);
        }
    }

    fn risposta(&mut self, r: ContentDialogResult, contesto: &ComponentContext<Self>) {
        let Some((_, d)) = self.domande.pop_front() else { return };
        // Dove si può perdere qualcosa, il pulsante già scelto (il primo) è "Annulla".
        let secondo = r == ContentDialogResult::Secondary;
        match d {
            Domanda::Errore(..) => {}
            Domanda::Salvare(poi) if r == ContentDialogResult::Primary => self.salva(poi, contesto),
            Domanda::Salvare(poi) if secondo => self.fai(poi, contesto),
            Domanda::Cambiato(lato, poi) if secondo => {
                self.salva_lato(lato, true, &poi);
                self.dopo_salvato(poi, contesto);
            }
            Domanda::Sovrascrivi(da, lavori) if secondo => self.avvia_copia(da, lavori, true, contesto),
            Domanda::SenzaCestino(da, lavori) if secondo => {
                self.avvia_copia(da, lavori, false, contesto);
            }
            _ => {}
        }
    }

    // Le viste.

    fn pulsante(icona: impl Into<View>, aiuto: Testo, acceso: bool, clic: Callback<()>) -> View {
        Button::new()
            .style(ButtonStyle::Subtle)
            .is_enabled(acceso)
            .on_click(clic)
            .automation_name(t(aiuto))
            .content(icona)
            .tooltip(t(aiuto))
    }

    fn casella(testo: Testo, si: bool, cambia: Callback<bool>) -> View {
        CheckBox::new().is_checked(si).on_is_checked_changed(cambia).content(t(testo))
    }

    fn barra(&self, vista: &mut ViewContext<Self>) -> View {
        let mut v: Vec<KeyedView> = Vec::new();
        let mut metti = |icona: View, aiuto: Testo, acceso: bool, m: Messaggio| {
            let b = Self::pulsante(icona, aiuto, acceso, vista.message(m));
            v.push(KeyedView::new(v.len() as u64, b));
        };
        let icona = |s: Symbol| -> View { SymbolIcon::new().symbol(s).into() };
        let segno = |s: &str| -> View { TextBlock::new().text(s).font_size(16.0).into() };
        let clic = Messaggio::Clic;
        metti(icona(Symbol::Add), Testo::Nuovo, true, clic(Comando::Nuovo));
        match &self.contenuto {
            Contenuto::Testo(f) => {
                let ce_ne = !f.c.blocchi().is_empty();
                let altre = ce_ne || self.serie.is_some();
                let scelta = f.corrente.is_some();
                metti(segno("↑"), Testo::Precedente, altre, clic(Comando::Precedente));
                metti(segno("↓"), Testo::Successiva, altre, clic(Comando::Successiva));
                metti(segno("←"), Testo::CopiaSx, scelta, clic(Comando::CopiaSx));
                metti(segno("→"), Testo::CopiaDx, scelta, clic(Comando::CopiaDx));
                metti(segno("⇤"), Testo::TuttoSx, ce_ne, Messaggio::TuttoDa(Lato::Dx));
                metti(segno("⇥"), Testo::TuttoDx, ce_ne, Messaggio::TuttoDa(Lato::Sx));
                metti(icona(Symbol::Undo), Testo::Annulla, f.c.si_annulla(), clic(Comando::Annulla));
                metti(icona(Symbol::Redo), Testo::Ripeti, f.c.si_ripete(), clic(Comando::Ripeti));
                metti(icona(Symbol::Save), Testo::Salva, f.da_salvare(), clic(Comando::Salva));
                metti(icona(Symbol::Refresh), Testo::Ricarica, true, clic(Comando::Ricarica));
            }
            Contenuto::Cartelle(c) => {
                let pronte = c.lavoro.is_none() && !c.copio;
                let si = |da| pronte && !c.da_copiare(da).is_empty();
                let ce_ne = pronte && c.voci.iter().any(|v| !v.stato.uguale());
                metti(segno("↑"), Testo::Precedente, ce_ne, clic(Comando::Precedente));
                metti(segno("↓"), Testo::Successiva, ce_ne, clic(Comando::Successiva));
                metti(segno("←"), Testo::CopiaSx, si(Lato::Dx), clic(Comando::CopiaSx));
                metti(segno("→"), Testo::CopiaDx, si(Lato::Sx), clic(Comando::CopiaDx));
                metti(icona(Symbol::Refresh), Testo::Ricarica, !c.copio, clic(Comando::Ricarica));
            }
            Contenuto::Altro(..) if self.serie.is_some() => {
                metti(segno("↑"), Testo::Precedente, true, clic(Comando::Precedente));
                metti(segno("↓"), Testo::Successiva, true, clic(Comando::Successiva));
            }
            _ => {}
        }
        metti(icona(Symbol::Setting), Testo::Impostazioni, true, Messaggio::Impostazioni);
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(2.0)
            .margin(Thickness::new(8.0, 0.0, 8.0, 0.0))
            .vertical_alignment(VerticalAlignment::Center)
            .keyed_children(v)
    }

    fn inizio(&self, vista: &mut ViewContext<Self>) -> View {
        let riga = |i: usize, vista: &mut ViewContext<Self>| -> View {
            let nome = t(if i == 0 { Testo::Sinistra } else { Testo::Destra });
            StackPanel::new().orientation(Orientation::Horizontal).spacing(8.0).children((
                TextBlock::new().text(nome).width(70.0).vertical_alignment(VerticalAlignment::Center),
                TextBox::new()
                    .text(self.campi[i].clone())
                    .on_text_changed(vista.callback(move |s| Messaggio::Campo(i, s)))
                    .width(480.0)
                    .automation_name(nome),
                Button::new().on_click(vista.message(Messaggio::Sfoglia(i, false))).content(t(Testo::File)),
                Button::new().on_click(vista.message(Messaggio::Sfoglia(i, true))).content(t(Testo::Cartella)),
            ))
        };
        let (prima, seconda) = (riga(0, vista), riga(1, vista));
        StackPanel::new()
            .spacing(14.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                TextBlock::new()
                    .text(t(Testo::Invito))
                    .font_size(22.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .horizontal_alignment(HorizontalAlignment::Center),
                TextBlock::new()
                    .text(t(Testo::Trascina))
                    .foreground(GRIGIO)
                    .horizontal_alignment(HorizontalAlignment::Center),
                prima,
                seconda,
                TextBlock::new()
                    .text(self.avviso.clone())
                    .foreground(ThemeBrush::SystemCritical)
                    .text_wrapping(Some(TextWrapping::Wrap))
                    .max_width(700.0)
                    .horizontal_alignment(HorizontalAlignment::Center),
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(8.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .children((
                        Button::new().on_click(vista.message(Messaggio::Scambia)).content(t(Testo::Scambia)),
                        Button::new()
                            .style(ButtonStyle::Accent)
                            .on_click(vista.message(Messaggio::Confronta))
                            .content(t(Testo::Confronta)),
                    )),
            ))
    }

    fn attesa(testo: String) -> View {
        StackPanel::new()
            .spacing(12.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                ProgressRing::new().is_active(true),
                TextBlock::new().text(testo).horizontal_alignment(HorizontalAlignment::Center),
            ))
    }

    fn testo_corto(testo: String) -> TextBlock {
        TextBlock::new()
            .text(testo)
            .max_lines(1)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .vertical_alignment(VerticalAlignment::Center)
    }

    /// La mappa a sinistra, che fa anche da barra di scorrimento.
    fn mappa(
        &self,
        segni: Vec<std::ops::Range<f64>>,
        prima: usize,
        quante: usize,
        tutte: usize,
        vista: &mut ViewContext<Self>,
    ) -> View {
        let alta = self.alta();
        let mut v: Vec<KeyedView> = Vec::new();
        let tutte = tutte.max(quante).max(1) as f64;
        let vista_alta = (quante as f64 / tutte * alta).max(12.0);
        let da = (prima as f64 / tutte * alta).min(alta - vista_alta);
        v.push(KeyedView::new(
            0u64,
            Border::new()
                .background(Color::argb(80, 128, 128, 128))
                .corner_radius(CornerRadius::uniform(3.0))
                .width(MAPPA - 2.0)
                .height(vista_alta)
                .canvas_left(1.0)
                .canvas_top(da),
        ));
        for (i, s) in segni.into_iter().enumerate() {
            v.push(KeyedView::new(
                i as u64 + 1,
                Border::new()
                    .background(SEGNO)
                    .width(MAPPA - 8.0)
                    .height(s.end - s.start)
                    .canvas_left(4.0)
                    .canvas_top(s.start),
            ));
        }
        let vai = vista.callback(|e: PointerEventInfo| {
            Messaggio::Mappa(if e.is_left_button_pressed { e.y } else { f64::NAN })
        });
        Border::new()
            .background(Color::argb(18, 128, 128, 128))
            .width(MAPPA)
            .capture_pointer_on_press(true)
            .on_pointer_pressed(vai.clone())
            .on_pointer_moved(vai)
            .content(Canvas::new().keyed_children(v))
    }

    /// Una riga di un file: il numero e il testo.
    fn meta(&self, f: &Foglio, i: usize, lato: Lato, diversi: &[std::ops::Range<usize>], vista: &mut ViewContext<Self>) -> [View; 2] {
        let r = &f.righe[i];
        let n = r.righe[lato.i()];
        let sua = lato.i() as i32 * 3;
        let sfondo = match (n, r.blocco) {
            (None, _) => VUOTO,
            (_, None) => NIENTE,
            (_, b) if b == f.corrente => DIVERSA_SCELTA,
            _ => DIVERSA,
        };
        let numero = Border::new().grid_column(sua).background(sfondo).content(
            TextBlock::new()
                .text(n.map_or(String::new(), |n| (n + 1).to_string()))
                .font_size(12.0)
                .foreground(GRIGIO)
                .margin(Thickness::new(0.0, 0.0, 8.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Center),
        );
        if let Some(s) = f.scrivo.as_ref().filter(|s| (s.lato, s.riga) == (lato, i)) {
            let campo = TextBox::new()
                .element_ref(&self.campo)
                .text(s.testo.clone())
                // Così incollando più righe entrano tutte; Invio lo prendiamo noi.
                .accepts_return(true)
                .on_text_changed(vista.callback(move |s| Messaggio::Scritto(lato, i, s)))
                .grid_column(sua + 1);
            return [numero, campo.into()];
        }
        let testo = n.map_or("", |n| &f.c.documento(lato).righe[n].testo);
        let vuoto = Tratti::new();
        let tratti = n.map_or(&vuoto, |n| f.tratti(lato, n));
        let pezzi = pezzi(testo, diversi, tratti, f.colonna).into_iter().enumerate().map(|(k, p)| {
            let colore = p.genere.map(|g| {
                let [r, g, b] = g.colore(self.scuro);
                Color::argb(255, r, g, b)
            });
            let mut testo = p.testo;
            if testo.ends_with('\u{a0}') {
                // WinUI non misura gli spazi in fondo, nemmeno quelli fissi.
                testo.push('\u{2060}');
            }
            let t = TextBlock::new()
                .text(testo)
                .foreground_optional(colore)
                .vertical_alignment(VerticalAlignment::Center);
            let b = Border::new().background(if p.diverso { PAROLA } else { NIENTE }).content(t);
            KeyedView::new(k as u64, b)
        });
        let qui = f.cursore == (lato, i);
        let testo = Border::new()
            .grid_column(sua + 1)
            .background(sfondo)
            .border_brush(if qui { SEGNO } else { NIENTE })
            .border_thickness(Thickness::uniform(1.0))
            .padding(Thickness::new(4.0, 0.0, 0.0, 0.0))
            .on_pointer_pressed(vista.callback(move |_: PointerEventInfo| Messaggio::Riga(lato, i)))
            .content(StackPanel::new().orientation(Orientation::Horizontal).keyed_children(pezzi));
        [numero, testo]
    }

    fn foglio(&self, f: &Foglio, vista: &mut ViewContext<Self>) -> View {
        let cifre = Lato::TUTTI.iter().map(|l| f.c.documento(*l).righe.len()).max().unwrap_or(0);
        let numeri = GridLength::Pixel(20.0 + 8.0 * cifre.max(100).to_string().len() as f64);
        let colonne = [numeri, GridLength::STAR, GridLength::Pixel(FRECCE), numeri, GridLength::STAR];
        let fine = (f.prima + f.quante + 1).min(f.righe.len());
        let mut righe: Vec<KeyedView> = Vec::new();
        for i in f.prima..fine {
            let r = &f.righe[i];
            let diversi = match (r.blocco, r.righe) {
                (Some(_), [Some(a), Some(b)]) => parole(
                    &f.c.documento(Lato::Sx).righe[a].testo,
                    &f.c.documento(Lato::Dx).righe[b].testo,
                    self.opzioni,
                ),
                _ => Default::default(),
            };
            let [ns, ts] = self.meta(f, i, Lato::Sx, &diversi[0], vista);
            let [nd, td] = self.meta(f, i, Lato::Dx, &diversi[1], vista);
            // Le frecce stanno sulla prima riga che si vede di ogni differenza.
            let prima = i == f.prima || f.righe[i - 1].blocco != r.blocco;
            let frecce: View = match r.blocco.filter(|_| prima) {
                Some(b) => {
                    let freccia = |segno: &str, da: Lato, aiuto: Testo| {
                        Border::new()
                            .background(NIENTE)
                            .width(FRECCE / 2.0)
                            .on_pointer_pressed(
                                vista.callback(move |_: PointerEventInfo| Messaggio::Freccia(b, da)),
                            )
                            .automation_name(t(aiuto))
                            .content(
                                TextBlock::new()
                                    .text(segno)
                                    .foreground(SEGNO)
                                    .font_weight(FontWeight::BOLD)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
                            )
                    };
                    let (a, c) = (
                        freccia("←", Lato::Dx, Testo::CopiaSx),
                        freccia("→", Lato::Sx, Testo::CopiaDx),
                    );
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .grid_column(2)
                        .children((a, c))
                }
                None => View::empty(),
            };
            let scritta = f.scrivo.as_ref().is_some_and(|s| s.riga == i);
            let riga = Grid::new()
                .height(if scritta { RIGA_SCRITTA } else { RIGA })
                .columns(colonne)
                .children((ns, ts, frecce, nd, td));
            righe.push(KeyedView::new(i as u64, riga));
        }
        // Tre pixel per casella: più fini non si distinguono.
        let caselle = (self.alta() / 3.0) as usize;
        let segni = f.mappa(caselle).into_iter().map(|r| r.start as f64 * 3.0..r.end as f64 * 3.0);
        let mappa = self.mappa(segni.collect(), f.prima, f.quante, f.righe.len(), vista);
        Grid::new()
            .columns([GridLength::Pixel(MAPPA), GridLength::STAR])
            .children((mappa, StackPanel::new().grid_column(1).keyed_children(righe)))
    }

    fn elenco(&self, c: &Cartelle, vista: &mut ViewContext<Self>) -> View {
        if let Some(l) = &c.lavoro {
            let visti = con(Testo::NVisti, &[&l.visti.load(Ordering::Relaxed).to_string()]);
            return Self::attesa(format!("{}\n{visti}", t(Testo::Confronto)));
        }
        let fine = (c.prima + c.quante + 1).min(c.viste.len());
        let mut righe: Vec<KeyedView> = Vec::new();
        for i in c.prima..fine {
            let v = &c.voci[c.viste[i]];
            let mut nome = v.percorso.display().to_string();
            if v.cartella {
                nome.push('\\');
            }
            let uguale = v.stato.uguale();
            let riga = Border::new()
                .height(RIGA)
                .background(match (c.scelte.contains(&i), uguale) {
                    (true, _) => DIVERSA_SCELTA,
                    (_, true) => NIENTE,
                    _ => Color::argb(16, 224, 120, 40),
                })
                .border_brush(if c.cursore == i { SEGNO } else { NIENTE })
                .border_thickness(Thickness::uniform(1.0))
                .on_pointer_pressed(vista.callback(move |_: PointerEventInfo| Messaggio::Voce(i)))
                .content(Self::colonne([
                    nome,
                    nome_stato(&v.stato),
                    dettagli(v, Lato::Sx),
                    dettagli(v, Lato::Dx),
                ]));
            righe.push(KeyedView::new(i as u64, riga));
        }
        let mappa = self.mappa(Vec::new(), c.prima, c.quante, c.viste.len(), vista);
        Grid::new()
            .columns([GridLength::Pixel(MAPPA), GridLength::STAR])
            .children((mappa, StackPanel::new().grid_column(1).keyed_children(righe)))
    }

    /// Le quattro colonne dell'elenco delle cartelle.
    fn colonne(testi: [String; 4]) -> View {
        let [a, b, c, d] = testi;
        Grid::new()
            .columns([GridLength::Star(3.0), GridLength::Star(1.2), GridLength::Star(1.4), GridLength::Star(1.4)])
            .column_spacing(8.0)
            .margin(Thickness::new(6.0, 0.0, 6.0, 0.0))
            .children((
                Self::testo_corto(a),
                Self::testo_corto(b).grid_column(1),
                Self::testo_corto(c).grid_column(2),
                Self::testo_corto(d).grid_column(3),
            ))
    }

    fn testa(&self) -> View {
        match &self.contenuto {
            Contenuto::Testo(f) => {
                let [a, b] = Lato::TUTTI.map(|l| {
                    let d = f.c.documento(l);
                    let segno = if f.c.modificato(l) { "● " } else { "" };
                    let dove = d.percorso.parent().map_or(String::new(), |p| p.display().to_string());
                    // Il nome prima: se manca lo spazio si taglia la cartella.
                    let testo = format!("{segno}{} · {} · {dove}", nome(&d.percorso), d.formato());
                    Self::testo_corto(testo)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .grid_column(l.i() as i32)
                });
                Grid::new()
                    .columns([GridLength::STAR, GridLength::STAR])
                    .column_spacing(FRECCE)
                    .margin(Thickness::new(MAPPA + 8.0, 0.0, 8.0, 0.0))
                    .children((a, b))
            }
            Contenuto::Cartelle(c) => {
                let [a, b] = c.cartelle.each_ref().map(|p| p.display().to_string());
                let titoli = [
                    t(Testo::Nome).into(),
                    t(Testo::Stato).into(),
                    format!("{}: {a}", t(Testo::Sinistra)),
                    format!("{}: {b}", t(Testo::Destra)),
                ];
                Border::new().margin(Thickness::new(MAPPA, 0.0, 0.0, 0.0)).content(Self::colonne(titoli))
            }
            _ => View::empty(),
        }
    }

    fn stato(&self, vista: &mut ViewContext<Self>) -> View {
        let (testo, scelte): (String, View) = match &self.contenuto {
            Contenuto::Testo(f) => {
                let testo: String = match (f.c.esito(), f.corrente) {
                    (Esito::Differenze(n), Some(i)) => {
                        let quale = con(Testo::DiN, &[&(i + 1).to_string(), &n.to_string()]);
                        format!("{quale} · {TASTI}")
                    }
                    (Esito::Differenze(n), None) => format!("{} · {TASTI}", n_differenze(n)),
                    (Esito::Uguali, _) => t(Testo::Uguali).into(),
                    (Esito::CambiaFormato, _) => t(Testo::CambiaFormato).into(),
                    (Esito::UgualiIgnorando, _) => t(Testo::UgualiIgnorando).into(),
                };
                let testo = testo + &posizione(self.serie.as_ref());
                let o = self.opzioni;
                let scelte = StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(12.0)
                    .grid_column(1)
                    .children((
                        Self::casella(Testo::IgnoraSpazi, o.ignora_spazi, vista.callback(Messaggio::IgnoraSpazi)),
                        Self::casella(
                            Testo::IgnoraMaiuscole,
                            o.ignora_maiuscole,
                            vista.callback(Messaggio::IgnoraMaiuscole),
                        ),
                    ));
                (testo, scelte)
            }
            Contenuto::Cartelle(c) if c.lavoro.is_none() => {
                let ce_ne = c.voci.iter().any(|v| !v.stato.uguale());
                let tasti = if ce_ne { format!(" · {TASTI}") } else { String::new() };
                let testo = riassunto(c.voci.iter().map(|v| &v.stato), c.esclusi) + &tasti;
                let o = self.opzioni;
                let casella = |testo, si, cambia| -> View {
                    // Durante una copia l'elenco non si rifà.
                    CheckBox::new()
                        .is_checked(si)
                        .is_enabled(!c.copio)
                        .on_is_checked_changed(cambia)
                        .content(t(testo))
                };
                let scelte = StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(12.0)
                    .grid_row(1)
                    .children((
                        casella(Testo::MostraUguali, c.mostra_uguali, vista.callback(Messaggio::MostraUguali)),
                        casella(Testo::IgnoraACapo, c.ignora.a_capo, vista.callback(Messaggio::IgnoraACapo)),
                        casella(Testo::IgnoraSpazi, o.ignora_spazi, vista.callback(Messaggio::IgnoraSpazi)),
                        casella(
                            Testo::IgnoraMaiuscole,
                            o.ignora_maiuscole,
                            vista.callback(Messaggio::IgnoraMaiuscole),
                        ),
                    ));
                return Grid::new()
                    .rows([GridLength::STAR, GridLength::Pixel(SCELTE)])
                    .margin(Thickness::new(8.0, 0.0, 8.0, 0.0))
                    .children((Self::testo_corto(testo), scelte));
            }
            _ => return View::empty(),
        };
        Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .margin(Thickness::new(MAPPA + 8.0, 0.0, 8.0, 0.0))
            .children((Self::testo_corto(testo), scelte))
    }

    fn dialogo(&self, id: u64, d: &Domanda, vista: &mut ViewContext<Self>) -> View {
        let testo = |s: String| {
            ScrollViewer::new()
                .max_height(320.0)
                .content(TextBlock::new().text(s).text_wrapping(Some(TextWrapping::Wrap)))
        };
        let dialogo = ContentDialog::new()
            .is_open(true)
            .on_closed(vista.callback(move |r: ContentDialogResult| Messaggio::Risposta(id, r)));
        let rischio = |dialogo: ContentDialog, titolo: String, s: String| {
            dialogo
                .title(titolo)
                .primary_button_text(t(Testo::NonFarlo))
                .secondary_button_text(t(Testo::Sovrascrivi))
                .content(testo(s))
        };
        match d {
            Domanda::Salvare(_) => dialogo
                .title(t(Testo::SalvareModifiche))
                .primary_button_text(t(Testo::SalvaBottone))
                .secondary_button_text(t(Testo::NonSalvare))
                .close_button_text(t(Testo::NonFarlo))
                .content(testo(t(Testo::SalvareDettaglio).into())),
            Domanda::Cambiato(lato, _) => {
                let nome = match &self.contenuto {
                    Contenuto::Testo(f) => f.c.documento(*lato).percorso.display().to_string(),
                    _ => String::new(),
                };
                let s = con(Testo::CambiatoDettaglio, &[&nome]);
                rischio(dialogo, t(Testo::CambiatoSuDisco).into(), s)
            }
            Domanda::Sovrascrivi(_, l) => rischio(dialogo, sovrascrivere(l), t(Testo::NelCestino).into()),
            Domanda::SenzaCestino(_, l) => {
                rischio(dialogo, sovrascrivere(l), t(Testo::SenzaCestino).into())
            }
            Domanda::Errore(titolo, s) => {
                dialogo.title(*titolo).close_button_text(t(Testo::Chiudi)).content(testo(s.clone()))
            }
        }
    }
}

impl Component for Riscontro {
    type Input = ();
    type Message = Messaggio;

    fn create(_: &(), contesto: &ComponentContext<Self>) -> Self {
        // Se non riesce resta il carattere di Windows: si legge lo stesso.
        if let Err(e) = crate::carattere::fisso() {
            eprintln!("Carattere: {e}");
        }
        let comandi = Arc::new(Mutex::new(sistema::ascolta()));
        Self::aspetta(contesto, &comandi);
        contesto.spawn_background(|_| {
            std::thread::sleep(Duration::from_millis(250));
            Messaggio::Pronta
        });
        let (pittore, colori) = Pittore::nuovo();
        let colori = Arc::new(Mutex::new(colori));
        Self::aspetta_colori(contesto, &colori);
        let mut r = Riscontro {
            contenuto: Contenuto::Inizio,
            campi: Default::default(),
            prossimo: 0,
            avviso: String::new(),
            opzioni: impostazioni::opzioni(),
            serie: None,
            arrivo: None,
            numero: 0,
            domande: VecDeque::new(),
            contate: 0,
            area: (1200.0, 800.0),
            rotella: [0; 2],
            ultimo_clic: None,
            campo: ElementRef::new(),
            comandi,
            colora: impostazioni::colora_codice(),
            scuro: false,
            pittore,
            colori,
            chiesti: 0,
            esco: false,
            esco_dopo: false,
        };
        let file: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if file.first().is_some_and(|a| a.as_os_str() == SERIE) {
            let mut testo = String::new();
            let _ = std::io::stdin().read_to_string(&mut testo);
            r.serie = Serie::leggi(&testo);
            if let Some([a, b]) = r.serie.as_ref().map(Serie::file) {
                r.apri_questi(a, b, contesto);
            }
        } else {
            r.rilasciati(file, contesto);
        }
        r.segnala();
        r
    }

    fn update(&mut self, messaggio: Messaggio, contesto: &ComponentContext<Self>) {
        match messaggio {
            Messaggio::Comandi(comandi) => {
                // Vuoto solo se l'ascolto è finito.
                if !comandi.is_empty() {
                    for c in comandi {
                        self.comando(c, contesto);
                    }
                    Self::aspetta(contesto, &self.comandi);
                }
            }
            Messaggio::Clic(c) => self.comando(c, contesto),
            Messaggio::Pronta => {
                rustbox::finestra::icona();
                sistema::aggancia();
            }
            Messaggio::Misura(m) => {
                self.area = (m.width, m.height);
                let quante = self.quante();
                match &mut self.contenuto {
                    Contenuto::Testo(f) => {
                        f.quante = quante;
                        f.scorri(0);
                    }
                    Contenuto::Cartelle(c) => {
                        c.quante = quante;
                        c.scorri(0);
                    }
                    _ => {}
                }
            }
            Messaggio::Tema(t) => self.scuro = t == ColorScheme::Dark,
            Messaggio::Colori(p) => {
                let pronti = scarta(&p).unwrap_or_default();
                // Vuoto solo se il canale si è chiuso.
                if !pronti.is_empty() {
                    for c in pronti {
                        if let Contenuto::Testo(f) = &mut self.contenuto
                            && c.versione == self.chiesti
                            && !f.testo_nuovo
                        {
                            f.colori(c.lato, c.righe);
                        }
                    }
                    Self::aspetta_colori(contesto, &self.colori);
                }
            }
            Messaggio::Impostazioni => {
                if !rustbox::plancia::apri("riscontro") {
                    self.chiedi(Domanda::Errore(t(Testo::NonSiApre), "Plancia".into()));
                }
            }
            Messaggio::Campo(i, s) => self.campi[i] = s,
            Messaggio::Sfoglia(i, cartella) => {
                // Su un altro thread: dentro il ciclo della finestra la farebbe rientrare in sé stessa.
                contesto.spawn_background(move |_| {
                    let d = rfd::FileDialog::new();
                    Messaggio::Scelto(i, if cartella { d.pick_folder() } else { d.pick_file() })
                });
            }
            Messaggio::Scelto(i, Some(p)) => self.campi[i] = p.to_string_lossy().into_owned(),
            Messaggio::Scelto(_, None) => {}
            Messaggio::Scambia => self.campi.swap(0, 1),
            Messaggio::Confronta => self.dai_campi(contesto),
            Messaggio::Aperto(n, p) => {
                if n == self.numero
                    && let Some(a) = scarta(&p)
                {
                    match a {
                        Aperto::No(perche) => {
                            self.contenuto = Contenuto::Inizio;
                            self.avviso = perche;
                        }
                        Aperto::Contenuto(c) => {
                            self.contenuto = c;
                            // La finestra può essere cambiata mentre si leggeva.
                            let quante = self.quante();
                            if let Contenuto::Testo(f) = &mut self.contenuto {
                                f.quante = quante;
                                f.scorri(0);
                                if let Some(avanti) = self.arrivo.take() {
                                    f.arriva(avanti);
                                }
                            }
                            if let Contenuto::Cartelle(c) = &mut self.contenuto {
                                c.quante = quante;
                            }
                            self.confronta_cartelle(contesto);
                        }
                    }
                }
            }
            Messaggio::Elenco(n, p) => {
                if n == self.numero
                    && let Contenuto::Cartelle(c) = &mut self.contenuto
                {
                    c.lavoro = None;
                    match scarta(&p) {
                        Some(Ok(e)) => c.riempi(e),
                        Some(Err(e)) => self.chiedi(Domanda::Errore(t(Testo::NonSiApre), e)),
                        None => {}
                    }
                }
            }
            Messaggio::Conta(n) => {
                let lavora = matches!(&self.contenuto, Contenuto::Cartelle(c) if c.lavoro.is_some());
                if n == self.numero && lavora {
                    Self::conta(n, contesto);
                }
            }
            Messaggio::Copiati(da, p) => {
                if let Some(esito) = scarta(&p) {
                    self.copiati(da, esito, contesto);
                }
            }
            Messaggio::Riga(lato, i) => {
                if let Contenuto::Testo(f) = &mut self.contenuto {
                    // Il secondo clic sulla stessa riga comincia a scrivere.
                    if f.cursore == (lato, i) && f.scrivo.is_none() {
                        f.comincia();
                        Self::fuoco(8, contesto);
                    } else {
                        f.vai(lato, i);
                    }
                }
            }
            Messaggio::Voce(i) => {
                let doppio = self
                    .ultimo_clic
                    .is_some_and(|(j, quando)| i == j && quando.elapsed() < Duration::from_millis(500));
                self.ultimo_clic = (!doppio).then(|| (i, Instant::now()));
                if let Contenuto::Cartelle(c) = &mut self.contenuto {
                    let (ctrl, maiusc) = sistema::ctrl_maiusc();
                    c.scegli(i, ctrl, maiusc);
                    if doppio && !ctrl && !maiusc {
                        self.apri_voce();
                    }
                }
            }
            Messaggio::Freccia(b, da) => {
                if let Contenuto::Testo(f) = &mut self.contenuto {
                    f.copia(Some(b), da);
                }
            }
            Messaggio::TuttoDa(da) => {
                if let Contenuto::Testo(f) = &mut self.contenuto {
                    f.copia_tutto(da);
                }
            }
            Messaggio::Mappa(y) => {
                if y.is_finite() {
                    let dove = (y / self.alta()).clamp(0.0, 1.0);
                    let prima = |tutte: usize, quante: usize| {
                        ((dove * tutte as f64) as usize).saturating_sub(quante / 2)
                    };
                    match &mut self.contenuto {
                        Contenuto::Testo(f) => f.scorri_a(prima(f.righe.len(), f.quante)),
                        Contenuto::Cartelle(c) => c.scorri_a(prima(c.viste.len(), c.quante)),
                        _ => {}
                    }
                }
            }
            Messaggio::Scritto(lato, i, testo) => {
                if let Contenuto::Testo(f) = &mut self.contenuto
                    && let Some(s) = f.scrivo.as_mut().filter(|s| (s.lato, s.riga) == (lato, i))
                {
                    s.testo = testo;
                }
            }
            Messaggio::Fuoco(tentativi) => {
                let scrivo = matches!(&self.contenuto, Contenuto::Testo(f) if f.scrivo.is_some());
                if scrivo && !self.campo.request_focus() && tentativi > 0 {
                    Self::fuoco(tentativi - 1, contesto);
                }
            }
            Messaggio::IgnoraACapo(si) => {
                if let Contenuto::Cartelle(c) = &mut self.contenuto {
                    c.ignora.a_capo = si;
                    impostazioni::ricorda_ignora(c.ignora);
                    self.confronta_cartelle(contesto);
                }
            }
            Messaggio::IgnoraSpazi(si) => {
                self.opzioni.ignora_spazi = si;
                self.opzioni_cambiate(contesto);
            }
            Messaggio::IgnoraMaiuscole(si) => {
                self.opzioni.ignora_maiuscole = si;
                self.opzioni_cambiate(contesto);
            }
            Messaggio::MostraUguali(si) => {
                impostazioni::ricorda_mostra_uguali(si);
                if let Contenuto::Cartelle(c) = &mut self.contenuto {
                    c.mostra_uguali = si;
                    c.filtra();
                }
            }
            Messaggio::Rilasciato(DroppedData::StorageItems(file)) => {
                let file = file.into_iter().filter(|f| !f.path.is_empty()).map(|f| f.path.into());
                self.rilasciati(file.collect(), contesto);
            }
            Messaggio::Rilasciato(_) => {}
            Messaggio::Risposta(id, r) => {
                if self.domande.front().is_some_and(|d| d.0 == id) {
                    self.risposta(r, contesto);
                }
            }
        }
        self.chiedi_colori();
        self.segnala();
    }

    fn view(&self, _: &(), vista: &mut ViewContext<Self>) -> View {
        let titolo = match &self.contenuto {
            Contenuto::Inizio | Contenuto::Apro => None,
            Contenuto::Testo(f) => Some(Lato::TUTTI.map(|l| nome(&f.c.documento(l).percorso))),
            Contenuto::Cartelle(c) => Some(c.cartelle.each_ref().map(|p| nome(p))),
            Contenuto::Altro(p, _) => Some(p.each_ref().map(|p| nome(p))),
        };
        vista.window_title(match titolo {
            Some([a, b]) if a == b => format!("{a} — Riscontro"),
            Some([a, b]) => format!("{a} ↔ {b} — Riscontro"),
            None => "Riscontro".into(),
        });
        vista.window_visuals(WindowVisuals::new().client_size(1200.0, 800.0));
        let misura = vista.callback(Messaggio::Misura);
        vista.on_window_size(misura);
        let tema = vista.callback(Messaggio::Tema);
        vista.on_color_scheme(tema);

        let centro = match &self.contenuto {
            Contenuto::Inizio => self.inizio(vista),
            Contenuto::Apro => Self::attesa(String::new()),
            Contenuto::Testo(f) => self.foglio(f, vista),
            Contenuto::Cartelle(c) => self.elenco(c, vista),
            Contenuto::Altro([a, b], esito) => StackPanel::new()
                .spacing(12.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    TextBlock::new().text(esito.clone()).font_size(22.0),
                    TextBlock::new().text(t(Testo::NonTesto)).foreground(GRIGIO),
                    Self::testo_corto(a.display().to_string()),
                    Self::testo_corto(b.display().to_string()),
                )),
        };
        // Ogni tipo di pagina ha la sua chiave: passando dall'una all'altra si rifà da capo.
        let tipo = match &self.contenuto {
            Contenuto::Inizio => 0u64,
            Contenuto::Apro => 1,
            Contenuto::Testo(_) => 2,
            Contenuto::Cartelle(_) => 3,
            Contenuto::Altro(..) => 4,
        };
        let (barra, testa, stato) = (self.barra(vista), self.testa(), self.stato(vista));
        // Una chiave per domanda, così ognuna si apre come un dialogo nuovo.
        let domanda = self
            .domande
            .front()
            .map(|(id, d)| KeyedView::new(*id, self.dialogo(*id, d, vista)));
        Border::new()
            .background(ThemeBrush::SolidBackground)
            .drop_policy(
                DragDropPolicy::new().storage_items(DragDropAction::new(DragDropOperation::Copy)),
            )
            .on_drop(vista.callback(Messaggio::Rilasciato))
            .content(
                Grid::new()
                    .rows([
                        GridLength::Pixel(BARRA),
                        GridLength::Pixel(TESTA),
                        GridLength::STAR,
                        GridLength::Pixel(self.fondo()),
                    ])
                    .children((
                        barra,
                        Grid::new().grid_row(1).children((testa,)),
                        Grid::new().grid_row(2).keyed_children([KeyedView::new(tipo, centro)]),
                        Grid::new().grid_row(3).children((stato,)),
                        Grid::new().keyed_children(domanda),
                    )),
            )
    }
}

pub fn avvia() {
    // Ogni avvio è un programma a sé: `git difftool` aspetta che finisca, e intanto tiene i
    // suoi file provvisori.
    if let Err(e) = App::run_component::<Riscontro>(()) {
        eprintln!("Impossibile aprire la finestra: {e}");
    }
}
