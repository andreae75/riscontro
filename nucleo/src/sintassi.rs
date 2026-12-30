//! I colori del codice: riconosce il linguaggio dal nome del file (o dalla prima riga) e dice
//! di che genere è ogni pezzo di riga. Le definizioni sono quelle di Sublime Text e di bat.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, mpsc};

use syntect::parsing::{
    ParseState, Scope, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet, SyntaxSetBuilder,
};

use crate::Lato;

static INSIEME: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// Quelle che nella raccolta mancano, o che chiedono un motore scritto in C.
static NOSTRE: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let mut b = SyntaxSetBuilder::new();
    for testo in [
        include_str!("../sintassi/PowerShell.sublime-syntax"),
        include_str!("../sintassi/VisualBasic.sublime-syntax"),
    ] {
        // Se sono giuste lo dicono le prove; qui al peggio quel linguaggio resta senza colori.
        if let Ok(d) = SyntaxDefinition::load_from_str(testo, true, None) {
            b.add(d);
        }
    }
    b.build()
});

/// Oltre queste misure i colori costano più di quanto aiutino.
const RIGHE_MASSIME: usize = 50_000;
const RIGA_LUNGA: usize = 2_000;

/// Che cos'è un pezzo di codice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Genere {
    Commento,
    Stringa,
    Numero,
    /// Le parole del linguaggio: `if`, `return`, i tag di HTML.
    Parola,
    Tipo,
    Funzione,
}

impl Genere {
    pub const TUTTI: [Genere; 6] = [
        Genere::Commento,
        Genere::Stringa,
        Genere::Numero,
        Genere::Parola,
        Genere::Tipo,
        Genere::Funzione,
    ];

    /// Rosso, verde e blu. Niente arancione: quello è delle differenze.
    pub fn colore(self, scuro: bool) -> [u8; 3] {
        let [chiaro, di_notte] = match self {
            Genere::Commento => [0x59655C, 0xA3AFA5],
            Genere::Stringa => [0x12652B, 0x86E08F],
            Genere::Numero => [0x6B35C4, 0xCDB0FF],
            Genere::Parola => [0x0A4F9E, 0x8FC4FF],
            Genere::Tipo => [0x0B5D73, 0x6FDADA],
            Genere::Funzione => [0x95246B, 0xF7ABD6],
        };
        let c: u32 = if scuro { di_notte } else { chiaro };
        [(c >> 16) as u8, (c >> 8) as u8, c as u8]
    }
}

/// I pezzi colorati di una riga, in ordine e in byte; il resto è testo normale.
pub type Tratti = Vec<(Range<usize>, Genere)>;

#[derive(Clone, Copy)]
pub struct Linguaggio(&'static SyntaxSet, &'static SyntaxReference);

impl Linguaggio {
    /// `None` se è testo semplice o non si riconosce.
    pub fn di(percorso: &Path, prima_riga: &str) -> Option<Self> {
        let nome = percorso.file_name().unwrap_or_default().to_string_lossy();
        let estensione = percorso.extension().unwrap_or_default().to_string_lossy();
        let in_quale = |i: &'static SyntaxSet, e: &str| i.find_syntax_by_extension(e).map(|s| (i, s));
        // Il nome intero, per file come `Makefile`.
        in_quale(&INSIEME, &nome)
            .or_else(|| in_quale(&NOSTRE, &estensione))
            .or_else(|| in_quale(&INSIEME, &estensione))
            .or_else(|| INSIEME.find_syntax_by_first_line(prima_riga).map(|s| (&*INSIEME, s)))
            .filter(|(_, s)| s.name != "Plain Text")
            .map(|(i, s)| Linguaggio(i, s))
    }

    pub fn nome(self) -> &'static str {
        &self.1.name
    }
}

/// Dove si può ricominciare a leggere: prima di questa riga, in questo stato.
type Ripresa = (usize, ParseState, ScopeStack);

/// Ogni quante righe se ne tiene una.
const PASSO: usize = 100;

/// Tiene i colori di un file e, quando cambia, rifà solo il pezzo che serve.
struct Coloratore {
    linguaggio: Linguaggio,
    testi: Vec<String>,
    tratti: Vec<Tratti>,
    riprese: Vec<Ripresa>,
}

impl Coloratore {
    fn nuovo(l: Linguaggio) -> Self {
        let inizio = (0, ParseState::new(l.1), ScopeStack::new());
        Coloratore { linguaggio: l, testi: vec![], tratti: vec![], riprese: vec![inizio] }
    }

    /// `continua` riceve i colori fatti fin lì, ogni tanto; se dice di no ci si ferma, e la
    /// prossima volta si riparte da quel punto. Dice se è arrivato in fondo.
    fn aggiorna(&mut self, mut righe: Vec<String>, mut continua: impl FnMut(&[Tratti]) -> bool) -> bool {
        let n = righe.len();
        let vecchi = std::mem::take(&mut self.testi);
        let uguali = righe.iter().zip(&vecchi).take_while(|(a, b)| a == b).count();
        let restano = n.min(vecchi.len()) - uguali;
        let in_fondo =
            righe.iter().rev().zip(vecchi.iter().rev()).take(restano).take_while(|(a, b)| a == b).count();
        // Si riparte dall'ultima ripresa prima del cambiamento.
        let k = self.riprese.partition_point(|r| r.0 <= uguali);
        let dopo = self.riprese.split_off(k);
        let Some((da, mut stato, mut pila)) = self.riprese.last().cloned() else { return false };
        let mut vecchi_tratti = self.tratti.split_off(da);
        let mut dopo = dopo.into_iter().peekable();
        let mut finito = true;
        let mut buffer = String::new();
        for j in da..n {
            // Nelle righe rimaste uguali in fondo: se anche lo stato è quello di allora, è tutto fatto.
            if j >= n - in_fondo {
                let allora = j + vecchi.len() - n;
                while dopo.next_if(|r| r.0 < allora).is_some() {}
                if dopo.peek().is_some_and(|r| r.0 == allora && r.1 == stato && r.2 == pila) {
                    self.tratti.extend(vecchi_tratti.drain(allora - da..));
                    self.riprese.extend(dopo.map(|(r, s, p)| (r + j - allora, s, p)));
                    break;
                }
            }
            if self.riprese.last().is_some_and(|r| j >= r.0 + PASSO) {
                self.riprese.push((j, stato.clone(), pila.clone()));
            }
            self.tratti.push(riga(self.linguaggio, &righe[j], &mut stato, &mut pila, &mut buffer));
            if (j + 1 - da).is_multiple_of(500) && !continua(&self.tratti) {
                finito = false;
                break;
            }
        }
        righe.truncate(self.tratti.len());
        self.testi = righe;
        finito
    }
}

fn riga(l: Linguaggio, testo: &str, stato: &mut ParseState, pila: &mut ScopeStack, b: &mut String) -> Tratti {
    let mut tratti = Tratti::new();
    if testo.len() > RIGA_LUNGA {
        return tratti;
    }
    b.clear();
    b.push_str(testo);
    b.push('\n');
    // Una definizione sbagliata lascia la riga senza colori, e basta.
    let passi = stato.parse_line(b, l.0).unwrap_or_default();
    let mut da = 0;
    for (a, passo) in &passi {
        let a = (*a).min(testo.len());
        metti(&mut tratti, da..a, pila);
        da = a;
        let _ = pila.apply(passo);
    }
    metti(&mut tratti, da..testo.len(), pila);
    tratti
}

struct Richiesta {
    lato: Lato,
    versione: u64,
    percorso: PathBuf,
    righe: Vec<String>,
}

/// I colori di un file. Mentre si lavora su un file lungo arrivano prima quelli delle prime righe.
pub struct Colori {
    pub lato: Lato,
    pub versione: u64,
    pub righe: Vec<Tratti>,
    pub finito: bool,
}

/// Colora su un altro thread. Conta solo l'ultima richiesta di ogni lato: quelle superate si
/// lasciano a metà. Il thread finisce quando si butta il pittore.
pub struct Pittore {
    chiedi: mpsc::Sender<Richiesta>,
    ultime: Arc<[AtomicU64; 2]>,
}

impl Pittore {
    pub fn nuovo() -> (Self, mpsc::Receiver<Colori>) {
        let (chiedi, richieste) = mpsc::channel::<Richiesta>();
        let (consegna, colori) = mpsc::channel();
        let ultime: Arc<[AtomicU64; 2]> = Arc::default();
        let attuali = ultime.clone();
        std::thread::spawn(move || {
            let mut coloratori: [Option<Coloratore>; 2] = [None, None];
            for r in richieste {
                let i = r.lato.i();
                let vale = || attuali[i].load(Ordering::Relaxed) == r.versione;
                if !vale() {
                    continue;
                }
                let manda = |righe: &[Tratti], finito: bool| {
                    consegna
                        .send(Colori { lato: r.lato, versione: r.versione, righe: righe.to_vec(), finito })
                        .is_ok()
                };
                let prima = r.righe.first().map_or("", String::as_str);
                let l = Linguaggio::di(&r.percorso, prima).filter(|_| r.righe.len() <= RIGHE_MASSIME);
                let Some(l) = l else {
                    coloratori[i] = None;
                    if !manda(&[], true) {
                        return;
                    }
                    continue;
                };
                if coloratori[i].as_ref().is_none_or(|c| !std::ptr::eq(c.linguaggio.1, l.1)) {
                    coloratori[i] = None;
                }
                let c = coloratori[i].get_or_insert_with(|| Coloratore::nuovo(l));
                // Le prime righe subito, poi una volta ogni tanto.
                let mut prossime = 500;
                let finito = c.aggiorna(r.righe, |fatte| {
                    if fatte.len() >= prossime {
                        prossime = fatte.len() * 4;
                        manda(fatte, false);
                    }
                    vale()
                });
                if finito && !manda(&c.tratti, true) {
                    return;
                }
            }
        });
        (Pittore { chiedi, ultime }, colori)
    }

    /// `versione` deve crescere a ogni richiesta, e non essere zero.
    pub fn colora(&self, lato: Lato, versione: u64, percorso: &Path, righe: Vec<String>) {
        self.ultime[lato.i()].store(versione, Ordering::Relaxed);
        let _ = self.chiedi.send(Richiesta { lato, versione, percorso: percorso.into(), righe });
    }
}

impl Drop for Pittore {
    fn drop(&mut self) {
        for u in self.ultime.iter() {
            u.store(0, Ordering::Relaxed);
        }
    }
}

fn metti(tratti: &mut Tratti, dove: Range<usize>, pila: &ScopeStack) {
    if dove.is_empty() {
        return;
    }
    let Some(g) = genere(pila) else { return };
    match tratti.last_mut() {
        Some((u, ug)) if u.end == dove.start && *ug == g => u.end = dove.end,
        _ => tratti.push((dove, g)),
    }
}

/// Decide il nome più preciso che si conosce, dal più interno.
fn genere(pila: &ScopeStack) -> Option<Genere> {
    static NOMI: LazyLock<Vec<(Scope, Option<Genere>)>> = LazyLock::new(|| {
        use Genere::*;
        [
            ("comment", Some(Commento)),
            // Il codice dentro una stringa, come `${x}`, non è più stringa.
            ("meta.interpolation", None),
            ("meta.template.expression", None),
            ("string", Some(Stringa)),
            ("constant", Some(Numero)),
            ("keyword.operator.word", Some(Parola)),
            ("keyword.operator.logical.python", Some(Parola)),
            ("keyword.operator", None),
            ("keyword", Some(Parola)),
            ("storage", Some(Parola)),
            ("variable.language", Some(Parola)),
            ("variable.function", Some(Funzione)),
            ("entity.name.function", Some(Funzione)),
            ("support.function", Some(Funzione)),
            ("entity.name.tag", Some(Parola)),
            ("entity.name.section", Some(Parola)),
            ("markup.heading", Some(Parola)),
            ("entity.name", Some(Tipo)),
            ("entity.other", Some(Tipo)),
            ("support", Some(Tipo)),
        ]
        .into_iter()
        .filter_map(|(n, g)| Some((Scope::new(n).ok()?, g)))
        .collect()
    });
    pila.as_slice()
        .iter()
        .rev()
        .find_map(|s| NOMI.iter().find(|(n, _)| n.is_prefix_of(*s)).map(|(_, g)| *g))
        .flatten()
}

#[cfg(test)]
mod prove {
    use super::*;

    fn righe(codice: &str) -> Vec<String> {
        codice.lines().map(String::from).collect()
    }

    fn di(nome: &str, codice: &str) -> Vec<(String, Genere)> {
        let righe = righe(codice);
        let mut c = Coloratore::nuovo(Linguaggio::di(Path::new(nome), &righe[0]).expect(nome));
        assert!(c.aggiorna(righe.clone(), |_| true));
        let mut v = Vec::new();
        for (r, t) in righe.iter().zip(&c.tratti) {
            v.extend(t.iter().map(|(d, g)| (r[d.clone()].to_string(), *g)));
        }
        v
    }

    #[test]
    fn riconosce_i_linguaggi_principali() {
        for (nome, atteso) in [
            ("a.rs", "Rust"), ("A.RS", "Rust"), ("a.py", "Python"), ("a.js", "JavaScript"),
            ("a.ts", "TypeScript"), ("a.tsx", "TypeScriptReact"), ("a.c", "C"), ("a.cpp", "C++"),
            ("a.cs", "C#"), ("a.java", "Java"), ("a.go", "Go"), ("a.php", "PHP"), ("a.rb", "Ruby"),
            ("a.swift", "Swift"), ("a.kt", "Kotlin"), ("a.html", "HTML"), ("a.css", "CSS"),
            ("a.xml", "XML"), ("a.json", "JSON"), ("a.yaml", "YAML"), ("a.toml", "TOML"),
            ("a.sql", "SQL"), ("a.sh", "Bourne Again Shell (bash)"), ("a.bat", "Batch File"),
            ("a.md", "Markdown"), ("a.lua", "Lua"), ("a.ini", "INI"), ("Makefile", "Makefile"),
            ("Dockerfile", "Dockerfile"), ("a.ps1", "PowerShell"), ("a.vb", "Visual Basic"),
            ("a.bas", "Visual Basic"),
        ] {
            assert_eq!(Linguaggio::di(Path::new(nome), "").map(Linguaggio::nome), Some(atteso), "{nome}");
        }
        assert!(Linguaggio::di(Path::new("a.txt"), "ciao").is_none());
        assert!(Linguaggio::di(Path::new("senza"), "ciao").is_none());
        assert!(Linguaggio::di(Path::new("senza"), "#!/bin/bash").is_some());
    }

    #[test]
    fn colora_i_pezzi_giusti() {
        use Genere::*;
        for (nome, codice, attesi) in [
            (
                "a.rs",
                "// perché\nlet x: u32 = f(\"è\", 12);\n/* a\nb */ if x",
                &[("// perché", Commento), ("f", Funzione), ("\"è\"", Stringa), ("12", Numero), ("b */", Commento), ("if", Parola)][..],
            ),
            ("a.py", "def f(a): # c\n    return 'x'", &[("def", Parola), ("f", Funzione), ("# c", Commento), ("'x'", Stringa)]),
            ("a.ts", "const a: string = `x${b}y`;", &[("const", Parola), ("string", Tipo), ("`x", Stringa), ("y`", Stringa)]),
            ("a.html", "<p class=\"x\">ciao</p>", &[("p", Parola), ("class", Tipo), ("\"x\"", Stringa)]),
            (
                "a.ps1",
                "<# a\nb #>\nif ($a -eq $true) { Get-Item \"x$(Get-Date)y\" } # c\n@\"\nz\n\"@\n[int]3MB",
                &[
                    ("b #>", Commento), ("if", Parola), ("-eq", Parola), ("$true", Numero), ("Get-Item", Funzione),
                    ("\"x", Stringa), ("Get-Date", Funzione), ("y\"", Stringa), ("# c", Commento), ("z", Stringa),
                    ("[int]", Tipo), ("3MB", Numero),
                ],
            ),
            (
                "a.vb",
                "Public Sub Vai(x As Integer) ' c\n  s = \"a\"\"b\" & 12\nEnd Sub",
                &[
                    ("Public", Parola), ("Vai", Funzione), ("Integer", Tipo), ("' c", Commento),
                    ("\"a\"\"b\"", Stringa), ("12", Numero), ("End", Parola),
                ],
            ),
        ] {
            let v = di(nome, codice);
            for (t, g) in attesi {
                assert!(v.iter().any(|(a, b)| a == t && b == g), "{nome}: {t} {g:?} in {v:?}");
            }
        }
    }

    /// Aggiornare a pezzi deve dare lo stesso risultato che rifare tutto.
    #[test]
    fn a_pezzi_o_tutto_insieme_e_uguale() {
        let base = righe(include_str!("confronto.rs"));
        let l = Linguaggio::di(Path::new("a.rs"), "").unwrap();
        let mut c = Coloratore::nuovo(l);
        let mut r = base.clone();
        let mut caso = 7u64;
        let mut a_caso = |n: usize| {
            caso = caso.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (caso >> 33) as usize % n
        };
        for giro in 0..25 {
            let da = a_caso(r.len());
            let a = (da + a_caso(4)).min(r.len());
            let nuove = ["/*", "*/", "let a = \"x", "\"; // b", "fn f() {}"][..a_caso(4)].iter();
            r.splice(da..a, nuove.map(|s| s.to_string()));
            // Ogni tanto ci si ferma a metà, come quando si scrive in fretta.
            if giro % 5 == 0 {
                c.aggiorna(r.clone(), |_| false);
            }
            assert!(c.aggiorna(r.clone(), |_| true));
            let mut intero = Coloratore::nuovo(l);
            intero.aggiorna(r.clone(), |_| true);
            assert_eq!(c.testi, r);
            assert!(c.tratti == intero.tratti, "giro {giro}");
        }
        assert!(c.aggiorna(vec![], |_| true) && c.tratti.is_empty());
        assert!(c.aggiorna(base.clone(), |_| true) && c.tratti.len() == base.len());
    }

    #[test]
    fn il_pittore_risponde_all_ultima_richiesta() {
        let (p, colori) = Pittore::nuovo();
        for v in 1..=5 {
            p.colora(Lato::Dx, v, Path::new("a.rs"), vec![format!("let a = {v};")]);
        }
        let ultima = colori.iter().find(|c| c.versione == 5).unwrap();
        assert!(ultima.finito && ultima.lato == Lato::Dx && !ultima.righe[0].is_empty());
        p.colora(Lato::Sx, 6, Path::new("a.txt"), vec!["ciao".into()]);
        assert!(colori.iter().next().unwrap().righe.is_empty());
        drop(p);
        assert!(colori.iter().next().is_none());
    }

    #[test]
    #[ignore = "misura i tempi"]
    fn quanto_costa() {
        let t = righe(include_str!("confronto.rs"));
        let mut r: Vec<String> = t.into_iter().cycle().take(10_000).collect();
        let mut c = Coloratore::nuovo(Linguaggio::di(Path::new("a.rs"), "").unwrap());
        for cosa in ["tutto", "una riga"] {
            let t = std::time::Instant::now();
            c.aggiorna(r.clone(), |_| true);
            println!("{cosa}: {:?}", t.elapsed());
            r[5000].push_str(" // x");
        }
    }
}
