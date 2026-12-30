//! Il confronto di due testi: le differenze, le copie da una parte all'altra, annulla e ripeti.

use std::borrow::Cow;
use std::ops::Range;
use std::time::{Duration, Instant};

use imara_diff::{Algorithm, Diff, InternedInput};

use crate::documento::dividi;
use crate::{Documento, ErroreSalva, Fine, Lato, Riga};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Opzioni {
    pub ignora_spazi: bool,
    pub ignora_maiuscole: bool,
}

/// Una differenza: le righe di sinistra al posto di quelle di destra. Una delle due può essere vuota.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Blocco {
    pub righe: [Range<usize>; 2],
}

/// Una riga della vista affiancata; `None` dove da quella parte non c'è niente.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Affiancata {
    pub righe: [Option<usize>; 2],
    /// La differenza a cui appartiene.
    pub blocco: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Esito {
    /// Identici, byte per byte.
    Uguali,
    /// Lo stesso testo, ma con a capo o codifica diversi.
    CambiaFormato,
    /// Diversi solo in quello che si è scelto di ignorare.
    UgualiIgnorando,
    Differenze(usize),
}

/// Quello che la finestra deve rifare nella sua copia del testo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cambio {
    pub lato: Lato,
    pub da: usize,
    pub tolte: usize,
    pub messe: usize,
}

struct Modifica {
    lato: Lato,
    da: usize,
    prima: Vec<Riga>,
    dopo: Vec<Riga>,
    /// Le versioni del documento, per sapere se è tornato quello salvato.
    versioni: (u64, u64),
    /// Se viene dalla tastiera, quando: i tasti battuti di seguito si annullano insieme.
    battuta: Option<Instant>,
}

pub struct Confronto {
    documenti: [Documento; 2],
    opzioni: Opzioni,
    blocchi: Vec<Blocco>,
    annulla: Vec<Modifica>,
    ripeti: Vec<Modifica>,
    versione: [u64; 2],
    salvata: [u64; 2],
    ultima: u64,
}

const DI_SEGUITO: Duration = Duration::from_millis(1500);

pub(crate) fn chiave(testo: &str, o: Opzioni) -> Cow<'_, str> {
    let mut c = Cow::Borrowed(testo);
    if o.ignora_spazi {
        c = Cow::Owned(testo.chars().filter(|c| !c.is_whitespace()).collect());
    }
    if o.ignora_maiuscole {
        c = Cow::Owned(c.to_lowercase());
    }
    c
}

impl Confronto {
    pub fn nuovo(sx: Documento, dx: Documento, opzioni: Opzioni) -> Self {
        let mut c = Confronto {
            documenti: [sx, dx],
            opzioni,
            blocchi: Vec::new(),
            annulla: Vec::new(),
            ripeti: Vec::new(),
            versione: [0; 2],
            salvata: [0; 2],
            ultima: 0,
        };
        c.ricalcola();
        c
    }

    pub fn documento(&self, lato: Lato) -> &Documento {
        &self.documenti[lato.i()]
    }

    pub fn blocchi(&self) -> &[Blocco] {
        &self.blocchi
    }

    pub fn opzioni(&self) -> Opzioni {
        self.opzioni
    }

    pub fn scegli_opzioni(&mut self, opzioni: Opzioni) {
        self.opzioni = opzioni;
        self.ricalcola();
    }

    pub fn modificato(&self, lato: Lato) -> bool {
        self.versione[lato.i()] != self.salvata[lato.i()]
    }

    pub fn si_annulla(&self) -> bool {
        !self.annulla.is_empty()
    }

    pub fn si_ripete(&self) -> bool {
        !self.ripeti.is_empty()
    }

    pub fn esito(&self) -> Esito {
        let [a, b] = &self.documenti;
        if !self.blocchi.is_empty() {
            Esito::Differenze(self.blocchi.len())
        } else if a.righe.iter().map(|r| &r.testo).ne(b.righe.iter().map(|r| &r.testo)) {
            Esito::UgualiIgnorando
        } else if a.codifica != b.codifica || a.righe != b.righe {
            Esito::CambiaFormato
        } else {
            Esito::Uguali
        }
    }

    fn ricalcola(&mut self) {
        let chiavi = |d: &Documento| -> Vec<String> {
            d.righe.iter().map(|r| chiave(&r.testo, self.opzioni).into_owned()).collect()
        };
        let [a, b] = [chiavi(&self.documenti[0]), chiavi(&self.documenti[1])];
        let mut testi: InternedInput<&str> = InternedInput::default();
        testi.update_before(a.iter().map(String::as_str));
        testi.update_after(b.iter().map(String::as_str));
        let mut diff = Diff::compute(Algorithm::Histogram, &testi);
        diff.postprocess_lines(&testi);
        self.blocchi = diff
            .hunks()
            .map(|h| Blocco {
                righe: [
                    h.before.start as usize..h.before.end as usize,
                    h.after.start as usize..h.after.end as usize,
                ],
            })
            .collect();
    }

    /// Le righe una di fronte all'altra, con i vuoti dove da una parte mancano.
    pub fn affiancate(&self) -> Vec<Affiancata> {
        let mut righe = Vec::new();
        let (mut a, mut b) = (0, 0);
        let uguali = |a: &mut usize, b: &mut usize, fino: usize, righe: &mut Vec<Affiancata>| {
            while *a < fino {
                righe.push(Affiancata { righe: [Some(*a), Some(*b)], blocco: None });
                *a += 1;
                *b += 1;
            }
        };
        for (i, blocco) in self.blocchi.iter().enumerate() {
            let [sx, dx] = &blocco.righe;
            uguali(&mut a, &mut b, sx.start, &mut righe);
            for n in 0..sx.len().max(dx.len()) {
                let di = |r: &Range<usize>| (n < r.len()).then_some(r.start + n);
                righe.push(Affiancata { righe: [di(sx), di(dx)], blocco: Some(i) });
            }
            (a, b) = (sx.end, dx.end);
        }
        uguali(&mut a, &mut b, self.documenti[0].righe.len(), &mut righe);
        righe
    }

    /// Mette `dopo` al posto delle righe `quali`, e se lo ricorda per annullare.
    fn modifica(
        &mut self,
        lato: Lato,
        quali: Range<usize>,
        mut dopo: Vec<Riga>,
        battuta: Option<Instant>,
    ) -> Cambio {
        let d = &self.documenti[lato.i()];
        let prevalente = d.fine_prevalente();
        let mut da = quali.start;
        let in_fondo = quali.end == d.righe.len();
        // Aggiungendo in fondo, la riga che finiva il file senza a capo adesso lo vuole.
        if in_fondo && !dopo.is_empty() && da > 0 && d.righe[da - 1].fine == Fine::Niente {
            da -= 1;
            dopo.insert(0, d.righe[da].clone());
        }
        let quante = dopo.len();
        for (i, r) in dopo.iter_mut().enumerate() {
            if r.fine == Fine::Niente && !(in_fondo && i + 1 == quante) {
                r.fine = prevalente.unwrap_or(Fine::Lf);
            }
        }
        self.ultima += 1;
        let m = Modifica {
            lato,
            da,
            prima: d.righe[da..quali.end].to_vec(),
            dopo,
            versioni: (self.versione[lato.i()], self.ultima),
            battuta,
        };
        let cambio = self.applica(&m, true);
        self.ripeti.clear();
        match self.annulla.last_mut() {
            Some(p) if di_seguito(p, &m) => {
                p.dopo = m.dopo;
                p.versioni.1 = m.versioni.1;
                p.battuta = m.battuta;
            }
            _ => self.annulla.push(m),
        }
        cambio
    }

    fn applica(&mut self, m: &Modifica, avanti: bool) -> Cambio {
        let (via, metti, versione) = if avanti {
            (&m.prima, &m.dopo, m.versioni.1)
        } else {
            (&m.dopo, &m.prima, m.versioni.0)
        };
        let d = &mut self.documenti[m.lato.i()];
        d.righe.splice(m.da..m.da + via.len(), metti.iter().cloned());
        self.versione[m.lato.i()] = versione;
        self.ricalcola();
        Cambio { lato: m.lato, da: m.da, tolte: via.len(), messe: metti.len() }
    }

    /// Le righe di `da` come si scrivono dall'altra parte: con gli a capo di quel file.
    fn per_l_altro(&self, da: Lato, quali: Range<usize>) -> Vec<Riga> {
        let fine = self.documento(da.altro()).fine_prevalente();
        let mut righe = self.documento(da).righe[quali].to_vec();
        for r in &mut righe {
            if r.fine != Fine::Niente {
                r.fine = fine.unwrap_or(r.fine);
            }
        }
        righe
    }

    /// Copia una differenza da una parte all'altra.
    pub fn copia(&mut self, blocco: usize, da: Lato) -> Option<Cambio> {
        let righe = self.blocchi.get(blocco)?.righe.clone();
        let nuove = self.per_l_altro(da, righe[da.i()].clone());
        let verso = da.altro();
        Some(self.modifica(verso, righe[verso.i()].clone(), nuove, None))
    }

    /// Copia tutte le differenze; si annulla in un colpo solo.
    pub fn copia_tutto(&mut self, da: Lato) -> Option<Cambio> {
        let verso = da.altro();
        let inizio = self.blocchi.first()?.righe[verso.i()].start;
        let mut arrivato = inizio;
        let mut nuove = Vec::new();
        for b in &self.blocchi {
            let suo = &b.righe[verso.i()];
            nuove.extend_from_slice(&self.documento(verso).righe[arrivato..suo.start]);
            nuove.extend(self.per_l_altro(da, b.righe[da.i()].clone()));
            arrivato = suo.end;
        }
        Some(self.modifica(verso, inizio..arrivato, nuove, None))
    }

    /// La finestra ha un testo nuovo, scritto dall'utente. Cambia solo le righe diverse: le
    /// altre tengono il loro a capo. `false` se non è cambiato niente.
    pub fn scrivi(&mut self, lato: Lato, testo: &str) -> bool {
        let mut nuove = dividi(testo);
        let d = self.documento(lato);
        let vecchie = &d.righe;
        let uguale = |a: &Riga, b: &Riga| {
            a.testo == b.testo && (a.fine == Fine::Niente) == (b.fine == Fine::Niente)
        };
        let prima = vecchie.iter().zip(&nuove).take_while(|(a, b)| uguale(a, b)).count();
        let dopo = vecchie[prima..]
            .iter()
            .rev()
            .zip(nuove[prima..].iter().rev())
            .take_while(|(a, b)| uguale(a, b))
            .count();
        let quali = prima..vecchie.len() - dopo;
        nuove.truncate(nuove.len() - dopo);
        nuove.drain(..prima);
        if quali.is_empty() && nuove.is_empty() {
            return false;
        }
        let prevalente = d
            .fine_prevalente()
            .or_else(|| self.documento(lato.altro()).fine_prevalente())
            .unwrap_or(Fine::Lf);
        for (i, r) in nuove.iter_mut().enumerate() {
            if r.fine != Fine::Niente {
                r.fine = vecchie[quali.clone()]
                    .get(i)
                    .map(|v| v.fine)
                    .filter(|f| *f != Fine::Niente)
                    .unwrap_or(prevalente);
            }
        }
        self.modifica(lato, quali, nuove, Some(Instant::now()));
        true
    }

    /// Per le finestre dove si scrive una riga alla volta: mette `testo` al posto delle righe
    /// `quali` (nessuna: lo aggiunge lì), o le toglie se è `None`. Se il testo ha degli a capo
    /// diventa più righe. `None` se non cambia niente.
    pub fn riscrivi(&mut self, lato: Lato, quali: Range<usize>, testo: Option<&str>) -> Option<Cambio> {
        let d = self.documento(lato);
        let vecchie = &d.righe[quali.clone()];
        let ultima = vecchie.last().or(d.righe.last().filter(|_| quali.end == d.righe.len()));
        let prevalente = d
            .fine_prevalente()
            .or_else(|| self.documento(lato.altro()).fine_prevalente())
            .unwrap_or(Fine::Lf);
        let mut nuove = testo.map(dividi).unwrap_or_default();
        if testo.is_some_and(str::is_empty) {
            nuove.push(Riga { testo: String::new(), fine: prevalente });
        }
        let quante = nuove.len();
        for (i, r) in nuove.iter_mut().enumerate() {
            // La riga cambiata tiene il suo a capo. Una riga vuota senza a capo non esisterebbe.
            r.fine = match ultima {
                Some(u) if i + 1 == quante && !(u.fine == Fine::Niente && r.testo.is_empty()) => u.fine,
                _ => prevalente,
            };
        }
        if nuove == vecchie {
            return None;
        }
        Some(self.modifica(lato, quali, nuove, None))
    }

    pub fn annulla(&mut self) -> Option<Cambio> {
        let m = self.annulla.pop()?;
        let c = self.applica(&m, false);
        self.ripeti.push(m);
        Some(c)
    }

    pub fn ripeti(&mut self) -> Option<Cambio> {
        let mut m = self.ripeti.pop()?;
        let c = self.applica(&m, true);
        m.battuta = None;
        self.annulla.push(m);
        Some(c)
    }

    pub fn salva(&mut self, lato: Lato, forza: bool) -> Result<(), ErroreSalva> {
        self.documenti[lato.i()].salva(forza)?;
        self.salvata[lato.i()] = self.versione[lato.i()];
        // Quello che si batte da qui in poi si annulla a parte.
        if let Some(m) = self.annulla.last_mut() {
            m.battuta = None;
        }
        Ok(())
    }
}

/// Si sta ancora scrivendo nella stessa riga?
fn di_seguito(prima: &Modifica, m: &Modifica) -> bool {
    let (Some(p), Some(a)) = (prima.battuta, m.battuta) else { return false };
    prima.lato == m.lato
        && prima.da == m.da
        && prima.dopo.len() == 1
        && m.prima.len() == 1
        && m.dopo.len() == 1
        && a.duration_since(p) < DI_SEGUITO
}

/// Parole, spazi, e ogni altro segno per conto suo.
fn pezzi(testo: &str) -> Vec<&str> {
    let tipo = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let mut pezzi = Vec::new();
    let mut inizio = 0;
    let mut prima = None;
    for (i, c) in testo.char_indices() {
        let ora = tipo(c);
        if prima.is_some_and(|p| p != ora || ora == 2) {
            pezzi.push(&testo[inizio..i]);
            inizio = i;
        }
        prima = Some(ora);
    }
    if inizio < testo.len() {
        pezzi.push(&testo[inizio..]);
    }
    pezzi
}

/// Le parole diverse tra due righe una di fronte all'altra: gli intervalli di byte in ognuna.
pub fn parole(a: &str, b: &str, opzioni: Opzioni) -> [Vec<Range<usize>>; 2] {
    // Oltre questa lunghezza (file compressi su una riga) non aiuta a leggere, e costa.
    const LUNGA: usize = 20_000;
    if a.len() > LUNGA || b.len() > LUNGA {
        return [Vec::new(), Vec::new()];
    }
    let (pa, pb) = (pezzi(a), pezzi(b));
    let mut testi: InternedInput<Cow<str>> = InternedInput::default();
    testi.update_before(pa.iter().map(|p| chiave(p, opzioni)));
    testi.update_after(pb.iter().map(|p| chiave(p, opzioni)));
    let diff = Diff::compute(Algorithm::Myers, &testi);
    // Se in comune ci sono solo spazi e segni, le righe non si somigliano: tutto diverso.
    let in_comune = (0..pa.len()).any(|i| {
        !diff.is_removed(i as u32) && pa[i].chars().next().is_some_and(char::is_alphanumeric)
    });
    if !in_comune {
        let tutta = |s: &str| std::iter::once(0..s.len()).filter(|r| !r.is_empty()).collect();
        return [tutta(a), tutta(b)];
    }
    let raccogli = |pezzi: &[&str], diverso: &dyn Fn(u32) -> bool| {
        let mut parti: Vec<Range<usize>> = Vec::new();
        let mut dove = 0;
        for (i, p) in pezzi.iter().enumerate() {
            let fine = dove + p.len();
            let ignorato = opzioni.ignora_spazi && p.trim().is_empty();
            if diverso(i as u32) && !ignorato {
                match parti.last_mut() {
                    Some(u) if u.end == dove => u.end = fine,
                    _ => parti.push(dove..fine),
                }
            }
            dove = fine;
        }
        parti
    };
    [raccogli(&pa, &|i| diff.is_removed(i)), raccogli(&pb, &|i| diff.is_added(i))]
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::Codifica;

    fn doc(testo: &str) -> Documento {
        let mut d = Documento::vuoto("/non/esiste", Codifica::Utf8);
        d.righe = dividi(testo);
        d
    }

    fn con(a: &str, b: &str) -> Confronto {
        Confronto::nuovo(doc(a), doc(b), Opzioni::default())
    }

    fn vero(c: &Confronto, lato: Lato) -> String {
        let mut s = String::new();
        for r in &c.documento(lato).righe {
            s.push_str(&r.testo);
            s.push_str(match r.fine {
                Fine::Niente => "",
                Fine::Lf => "\n",
                Fine::CrLf => "\r\n",
                Fine::Cr => "\r",
                Fine::Paragrafo => "\u{2029}",
            });
        }
        s
    }

    #[test]
    fn trova_e_affianca() {
        let c = con("a\nb\nc\nd\n", "a\nX\nY\nc\nd\ne\n");
        assert_eq!(c.esito(), Esito::Differenze(2));
        let r: Vec<_> = c.affiancate().iter().map(|r| r.righe).collect();
        assert_eq!(
            r,
            [
                [Some(0), Some(0)],
                [Some(1), Some(1)],
                [None, Some(2)],
                [Some(2), Some(3)],
                [Some(3), Some(4)],
                [None, Some(5)],
            ]
        );
    }

    #[test]
    fn copia_e_annulla() {
        let mut c = con("a\nb\nc\n", "a\nc\nd\n");
        assert!(!c.modificato(Lato::Dx));
        c.copia(0, Lato::Sx).unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a\nb\nc\nd\n");
        c.copia(0, Lato::Sx).unwrap();
        assert_eq!(c.esito(), Esito::Uguali);
        assert!(c.modificato(Lato::Dx));
        c.annulla().unwrap();
        c.annulla().unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a\nc\nd\n");
        assert!(!c.modificato(Lato::Dx));
        assert!(c.annulla().is_none());
        c.ripeti().unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a\nb\nc\nd\n");
    }

    #[test]
    fn la_copia_prende_gli_a_capo_del_file_di_arrivo() {
        let mut c = con("a\nnuova\nb\n", "a\r\nb\r\n");
        c.copia(0, Lato::Sx).unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a\r\nnuova\r\nb\r\n");
        assert_eq!(c.esito(), Esito::CambiaFormato);
    }

    #[test]
    fn in_fondo_senza_a_capo_le_righe_non_si_attaccano() {
        let mut c = con("a\nb\nc", "a");
        c.copia(0, Lato::Sx).unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a\nb\nc");
        c.annulla().unwrap();
        assert_eq!(vero(&c, Lato::Dx), "a");
        c.copia(0, Lato::Dx).unwrap();
        assert_eq!(c.blocchi().len(), 0);
    }

    #[test]
    fn copia_tutto_tiene_le_parti_uguali() {
        let mut c = con("1\nA\n2\nB\n3\n", "1\r\nx\r\n2\r\ny\r\nz\r\n3\r\n");
        c.copia_tutto(Lato::Sx).unwrap();
        assert_eq!(vero(&c, Lato::Dx), "1\r\nA\r\n2\r\nB\r\n3\r\n");
        c.annulla().unwrap();
        assert_eq!(vero(&c, Lato::Dx), "1\r\nx\r\n2\r\ny\r\nz\r\n3\r\n");
        assert!(!c.si_annulla());
    }

    #[test]
    fn scrivere_non_tocca_gli_altri_a_capo() {
        // Un file con gli a capo misti: si cambia una riga sola.
        let mut c = con("a\r\nb\nc\r\n", "");
        assert!(!c.scrivi(Lato::Sx, "a\nb\nc\n"));
        assert!(c.scrivi(Lato::Sx, "a\nbb\nc\n"));
        assert_eq!(vero(&c, Lato::Sx), "a\r\nbb\nc\r\n");
        assert!(c.scrivi(Lato::Sx, "a\nbb\nin più\nc\n"));
        assert_eq!(vero(&c, Lato::Sx), "a\r\nbb\nin più\r\nc\r\n");
        assert!(c.scrivi(Lato::Sx, "a\nbb\nin più\nc"));
        assert_eq!(vero(&c, Lato::Sx), "a\r\nbb\nin più\r\nc");
        assert!(c.scrivi(Lato::Sx, ""));
        assert_eq!(vero(&c, Lato::Sx), "");
        while c.annulla().is_some() {}
        assert_eq!(vero(&c, Lato::Sx), "a\r\nb\nc\r\n");
        assert!(!c.modificato(Lato::Sx));
    }

    #[test]
    fn si_riscrive_una_riga_alla_volta() {
        let mut c = con("a\r\nb\nc", "");
        assert!(c.riscrivi(Lato::Sx, 1..2, Some("b")).is_none());
        c.riscrivi(Lato::Sx, 0..1, Some("A")).unwrap();
        c.riscrivi(Lato::Sx, 2..3, Some("C")).unwrap();
        assert_eq!(vero(&c, Lato::Sx), "A\r\nb\nC");
        c.riscrivi(Lato::Sx, 1..1, Some("")).unwrap();
        assert_eq!(vero(&c, Lato::Sx), "A\r\n\nb\nC");
        c.riscrivi(Lato::Sx, 1..2, None).unwrap();
        c.riscrivi(Lato::Sx, 3..3, Some("fine")).unwrap();
        assert_eq!(vero(&c, Lato::Sx), "A\r\nb\nC\nfine");
        c.riscrivi(Lato::Sx, 3..4, Some("")).unwrap();
        assert_eq!(vero(&c, Lato::Sx), "A\r\nb\nC\n\n");
        // Un file vuoto prende gli a capo dell'altro.
        c.riscrivi(Lato::Dx, 0..0, Some("x\ny")).unwrap();
        assert_eq!(vero(&c, Lato::Dx), "x\ny\n");
        while c.annulla().is_some() {}
        assert_eq!((vero(&c, Lato::Sx), vero(&c, Lato::Dx)), ("a\r\nb\nc".into(), "".into()));
    }

    #[test]
    fn i_tasti_di_seguito_si_annullano_insieme() {
        let mut c = con("a\n", "a\n");
        for t in ["ab\n", "abc\n", "abcd\n"] {
            c.scrivi(Lato::Sx, t);
        }
        c.annulla().unwrap();
        assert_eq!(vero(&c, Lato::Sx), "a\n");
    }

    #[test]
    fn ignora_quello_che_si_chiede() {
        let mut c = con("Ciao  mondo\n", "ciao mondo\n");
        assert_eq!(c.esito(), Esito::Differenze(1));
        c.scegli_opzioni(Opzioni { ignora_spazi: true, ignora_maiuscole: true });
        assert_eq!(c.esito(), Esito::UgualiIgnorando);
    }

    #[test]
    fn le_parole_diverse() {
        let o = Opzioni::default();
        assert_eq!(parole("let x = 1;", "let y = 1;", o), [vec![4..5], vec![4..5]]);
        assert_eq!(parole("è così", "è cosà", o), [vec![3..8], vec![3..8]]);
        assert_eq!(parole("uno", "due", o), [vec![0..3], vec![0..3]]);
        assert_eq!(parole("a b", "a  b", o), [vec![1..2], vec![1..3]]);
        let s = Opzioni { ignora_spazi: true, ..o };
        assert!(parole("a b", "a  b", s).iter().all(Vec::is_empty));
    }

    /// Tante modifiche a caso: annullandole tutte si torna al punto di partenza, e la
    /// finestra che segue i `Cambio` resta sempre d'accordo con il nucleo.
    #[test]
    fn a_caso() {
        let mut seme = 12345u64;
        let mut caso = move |n: usize| {
            seme ^= seme << 13;
            seme ^= seme >> 7;
            seme ^= seme << 17;
            (seme % n as u64) as usize
        };
        for _ in 0..300 {
            let mut testo = || {
                let n = caso(8);
                let mut s = String::new();
                for i in 0..n {
                    s.push_str(["a", "b", "c", ""][caso(4)]);
                    if i + 1 < n || caso(2) == 0 {
                        s.push_str(["\n", "\r\n"][caso(2)]);
                    }
                }
                s
            };
            let (a, b, x, y) = (testo(), testo(), testo(), testo());
            let mut c = con(&a, &b);
            let mut viste = [0, 1].map(|i| c.documenti[i].righe.clone());
            let mut segui = |c: &Confronto, k: Option<Cambio>| {
                if let Some(k) = k {
                    let nuove = c.documento(k.lato).righe[k.da..k.da + k.messe].to_vec();
                    viste[k.lato.i()].splice(k.da..k.da + k.tolte, nuove);
                }
                for i in 0..2 {
                    assert_eq!(viste[i], c.documenti[i].righe);
                    let n = viste[i].len();
                    assert!(viste[i].iter().take(n.max(1) - 1).all(|r| r.fine != Fine::Niente));
                }
            };
            let k = c.copia(0, Lato::Sx);
            segui(&c, k);
            let k = c.copia_tutto(Lato::Dx);
            segui(&c, k);
            assert!(c.blocchi().is_empty());
            c.scrivi(Lato::Sx, &x);
            c.scrivi(Lato::Dx, &y);
            for (l, t) in [(Lato::Sx, &x), (Lato::Dx, &y)] {
                let atteso: Vec<_> = dividi(t).into_iter().map(|r| r.testo).collect();
                let ora: Vec<_> = c.documento(l).righe.iter().map(|r| r.testo.clone()).collect();
                assert_eq!(ora, atteso);
            }
            while c.annulla().is_some() {}
            assert_eq!((vero(&c, Lato::Sx), vero(&c, Lato::Dx)), (a, b));
        }
    }
}
