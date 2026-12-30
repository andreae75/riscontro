//! Il confronto di due file di testo: che cosa si vede, dov'è il cursore, la riga che si scrive.
//! WinUI non lascia scorrere un elenco da programma: qui si tiene la prima riga che si vede, e
//! la finestra disegna solo quelle visibili.

use std::ops::Range;

use riscontro_nucleo::sintassi::{Genere, Tratti};
use riscontro_nucleo::{Affiancata, Cambio, Confronto, Documento, Lato, Opzioni};

/// Un pezzo di riga tutto uguale.
#[derive(Clone, Debug, PartialEq)]
pub struct Pezzo {
    pub testo: String,
    pub diverso: bool,
    pub genere: Option<Genere>,
}

/// Come si vede una riga: dal carattere `colonna` in poi, a pezzi.
/// Gli spazi diventano spazi fissi, che WinUI non toglie in fondo ai pezzi.
pub fn pezzi(testo: &str, diversi: &[Range<usize>], tratti: &Tratti, colonna: usize) -> Vec<Pezzo> {
    // Quello che sta di più in una finestra; il resto si vede andando di lato.
    const MASSIMO: usize = 1000;
    let mut v: Vec<Pezzo> = Vec::new();
    let mut colori = tratti.iter().peekable();
    let mut resto = diversi.iter().peekable();
    for (i, c) in testo.char_indices().skip(colonna).take(MASSIMO) {
        while resto.next_if(|r| r.end <= i).is_some() {}
        let diverso = resto.peek().is_some_and(|r| r.contains(&i));
        while colori.next_if(|t| t.0.end <= i).is_some() {}
        let genere = colori.peek().filter(|t| t.0.contains(&i)).map(|t| t.1);
        if v.last().is_none_or(|u| (u.diverso, u.genere) != (diverso, genere)) {
            v.push(Pezzo { testo: String::new(), diverso, genere });
        }
        if let Some(Pezzo { testo: s, .. }) = v.last_mut() {
            match c {
                '\t' => s.push_str(&"\u{a0}".repeat(8)),
                ' ' => s.push('\u{a0}'),
                c if c.is_control() => s.push('\u{fffd}'),
                c => s.push(c),
            }
        }
    }
    v
}

pub struct Scrivo {
    pub lato: Lato,
    /// La riga affiancata.
    pub riga: usize,
    pub testo: String,
    originale: String,
}

pub struct Foglio {
    pub c: Confronto,
    pub righe: Vec<Affiancata>,
    /// La prima riga che si vede, e quante ce ne stanno.
    pub prima: usize,
    pub quante: usize,
    /// Quanti caratteri si sono lasciati a sinistra.
    pub colonna: usize,
    pub corrente: Option<usize>,
    pub cursore: (Lato, usize),
    pub scrivo: Option<Scrivo>,
    /// I colori del codice, riga per riga; una riga appena cambiata resta senza finché non arrivano.
    tratti: [Vec<Tratti>; 2],
    /// Cambia con il testo: allora i colori vanno chiesti di nuovo.
    pub testo_nuovo: bool,
}

impl Foglio {
    pub fn nuovo(sx: Documento, dx: Documento, o: Opzioni, quante: usize) -> Self {
        let mut f = Foglio {
            c: Confronto::nuovo(sx, dx, o),
            righe: Vec::new(),
            prima: 0,
            quante,
            colonna: 0,
            corrente: None,
            cursore: (Lato::Dx, 0),
            scrivo: None,
            tratti: Default::default(),
            testo_nuovo: true,
        };
        f.righe = f.c.affiancate();
        f.muovi(true);
        f
    }

    fn aggiorna(&mut self) {
        self.righe = self.c.affiancate();
        self.cursore.1 = self.cursore.1.min(self.righe.len().saturating_sub(1));
        self.corrente = self.righe.get(self.cursore.1).and_then(|r| r.blocco);
        self.scorri_a(self.prima);
    }

    pub fn scorri_a(&mut self, prima: usize) {
        self.prima = prima.min(self.righe.len().saturating_sub(self.quante));
    }

    pub fn scorri(&mut self, di: isize) {
        self.scorri_a(self.prima.saturating_add_signed(di));
    }

    pub fn di_lato(&mut self, di: isize) {
        self.colonna = self.colonna.saturating_add_signed(di).min(100_000);
    }

    /// Porta il cursore su una riga, e la fa vedere.
    pub fn vai(&mut self, lato: Lato, riga: usize) {
        self.finisci();
        let riga = riga.min(self.righe.len().saturating_sub(1));
        self.cursore = (lato, riga);
        self.corrente = self.righe.get(riga).and_then(|r| r.blocco);
        self.mostra(riga);
    }

    fn mostra(&mut self, riga: usize) {
        if riga < self.prima {
            self.prima = riga;
        } else if riga >= self.prima + self.quante {
            self.scorri_a(riga + 1 - self.quante);
        }
    }

    /// La differenza dopo quella scelta, o dopo il cursore; o quella prima.
    /// `false` se non ce ne sono altre.
    pub fn muovi(&mut self, avanti: bool) -> bool {
        self.finisci();
        let qui = self.cursore.1;
        let quale = match (self.corrente, avanti) {
            (Some(b), true) => Some(b + 1).filter(|b| *b < self.c.blocchi().len()),
            (Some(b), false) => b.checked_sub(1),
            (None, true) => self.righe.iter().skip(qui).find_map(|r| r.blocco),
            (None, false) => self.righe[..qui].iter().rev().find_map(|r| r.blocco),
        };
        // In fondo (o in cima) resta su quella che c'è.
        if let Some(b) = quale {
            self.mostra_blocco(b);
        }
        quale.is_some()
    }

    /// Arrivando da un altro file: la prima differenza, o l'ultima tornando indietro.
    pub fn arriva(&mut self, avanti: bool) {
        let n = self.c.blocchi().len();
        if n > 0 {
            self.mostra_blocco(if avanti { 0 } else { n - 1 });
        }
    }

    fn mostra_blocco(&mut self, blocco: usize) {
        let Some(riga) = self.righe.iter().position(|r| r.blocco == Some(blocco)) else { return };
        self.corrente = Some(blocco);
        self.cursore.1 = riga;
        // Un terzo sotto il bordo, per vedere che cosa c'è prima.
        if riga < self.prima || riga + 1 >= self.prima + self.quante {
            self.scorri_a(riga.saturating_sub(self.quante / 3));
        }
    }

    pub fn copia(&mut self, blocco: Option<usize>, da: Lato) {
        self.finisci();
        if let Some(k) = blocco.or(self.corrente).and_then(|b| self.c.copia(b, da)) {
            self.fatto(k);
        }
    }

    pub fn copia_tutto(&mut self, da: Lato) {
        self.finisci();
        if let Some(k) = self.c.copia_tutto(da) {
            self.fatto(k);
        }
    }

    pub fn annulla(&mut self) {
        if let Some(k) = self.c.annulla() {
            self.fatto(k);
        }
    }

    pub fn ripeti(&mut self) {
        if let Some(k) = self.c.ripeti() {
            self.fatto(k);
        }
    }

    pub fn opzioni(&mut self, o: Opzioni) {
        self.finisci();
        self.c.scegli_opzioni(o);
        self.aggiorna();
    }

    pub fn colori(&mut self, lato: Lato, righe: Vec<Tratti>) {
        self.tratti[lato.i()] = righe;
    }

    pub fn tratti(&self, lato: Lato, n: usize) -> &Tratti {
        const NIENTE: &Tratti = &Tratti::new();
        self.tratti[lato.i()].get(n).unwrap_or(NIENTE)
    }

    /// Tiene i colori accanto alle loro righe.
    fn cambiato(&mut self, k: &Cambio) {
        let v = &mut self.tratti[k.lato.i()];
        if v.len() >= k.da + k.tolte {
            v.splice(k.da..k.da + k.tolte, std::iter::repeat_n(Tratti::new(), k.messe));
        } else {
            v.truncate(k.da);
        }
        self.testo_nuovo = true;
    }

    fn fatto(&mut self, k: Cambio) {
        self.cambiato(&k);
        self.aggiorna();
        if let Some(r) = self.affiancata(k.lato, k.da) {
            self.cursore.1 = r;
            self.corrente = self.righe[r].blocco;
            self.mostra(r);
        }
    }

    /// La riga affiancata dove sta la riga `n` di un file.
    fn affiancata(&self, lato: Lato, n: usize) -> Option<usize> {
        self.righe.iter().position(|r| r.righe[lato.i()] == Some(n))
    }

    /// Dove finirebbe nel file una riga scritta nella riga affiancata `riga`.
    fn posto(&self, lato: Lato, riga: usize) -> usize {
        self.righe[..riga.min(self.righe.len())]
            .iter()
            .rev()
            .find_map(|r| r.righe[lato.i()])
            .map_or(0, |n| n + 1)
    }

    /// Comincia a scrivere nella riga del cursore. Dove c'è un vuoto si scrive una riga nuova.
    pub fn comincia(&mut self) {
        self.finisci();
        let (lato, riga) = self.cursore;
        let testo = match self.righe.get(riga).map(|r| r.righe[lato.i()]) {
            Some(Some(n)) => self.c.documento(lato).righe[n].testo.clone(),
            Some(None) => String::new(),
            // Due file vuoti: non c'è nemmeno una riga.
            None => return self.aggiungi(),
        };
        self.scrivo = Some(Scrivo { lato, riga, originale: testo.clone(), testo });
        self.mostra(riga);
    }

    /// Quello che si è scritto va nel confronto.
    pub fn finisci(&mut self) {
        let Some(s) = self.scrivo.take() else { return };
        if s.testo == s.originale {
            return;
        }
        let quali = match self.righe.get(s.riga).and_then(|r| r.righe[s.lato.i()]) {
            Some(n) => n..n + 1,
            None => {
                let p = self.posto(s.lato, s.riga);
                p..p
            }
        };
        if let Some(k) = self.c.riscrivi(s.lato, quali, Some(&s.testo)) {
            self.fatto(k);
        }
    }

    pub fn rinuncia(&mut self) {
        self.scrivo = None;
    }

    /// Toglie la riga del cursore.
    pub fn togli(&mut self) {
        let (lato, riga) = self.cursore;
        if let Some(n) = self.righe.get(riga).and_then(|r| r.righe[lato.i()])
            && let Some(k) = self.c.riscrivi(lato, n..n + 1, None)
        {
            self.cambiato(&k);
            self.aggiorna();
        }
    }

    /// Una riga vuota sotto il cursore, pronta da scrivere.
    pub fn aggiungi(&mut self) {
        self.finisci();
        let (lato, riga) = self.cursore;
        let p = self.posto(lato, riga + 1);
        if let Some(k) = self.c.riscrivi(lato, p..p, Some("")) {
            self.cambiato(&k);
            self.aggiorna();
            if let Some(r) = self.affiancata(lato, p) {
                self.cursore.1 = r;
                self.comincia();
            }
        }
    }

    /// Dove sono le differenze in una mappa di `caselle`: gruppi di caselle vicine.
    pub fn mappa(&self, caselle: usize) -> Vec<Range<usize>> {
        let mut v: Vec<Range<usize>> = Vec::new();
        for (i, r) in self.righe.iter().enumerate() {
            if r.blocco.is_none() {
                continue;
            }
            let da = i * caselle / self.righe.len();
            let a = ((i + 1) * caselle / self.righe.len()).max(da + 1);
            match v.last_mut() {
                Some(u) if u.end >= da => u.end = u.end.max(a),
                _ => v.push(da..a),
            }
        }
        v
    }

    pub fn da_salvare(&self) -> bool {
        Lato::TUTTI.iter().any(|l| self.c.modificato(*l))
            || self.scrivo.as_ref().is_some_and(|s| s.testo != s.originale)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn foglio(a: &str, b: &str) -> Foglio {
        let d = |t: &str| {
            // Le prove girano insieme: ogni file ha il suo nome.
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("riscontro-f-{}-{n}", std::process::id()));
            std::fs::write(&p, t).unwrap();
            let d = Documento::apri(&p).unwrap();
            let _ = std::fs::remove_file(p);
            d
        };
        Foglio::nuovo(d(a), d(b), Opzioni::default(), 5)
    }

    fn testo(f: &Foglio, l: Lato) -> String {
        f.c.documento(l).testo_semplice()
    }

    #[test]
    fn si_scrive_anche_nei_vuoti() {
        let mut f = foglio("a\nb\nc\n", "a\nc\n");
        assert_eq!(f.cursore, (Lato::Dx, 1));
        f.comincia();
        f.scrivo.as_mut().unwrap().testo = "B".into();
        assert!(f.da_salvare());
        f.finisci();
        assert_eq!(testo(&f, Lato::Dx), "a\nB\nc\n");
        f.aggiungi();
        f.scrivo.as_mut().unwrap().testo = "in più".into();
        f.vai(Lato::Sx, 0);
        assert_eq!(testo(&f, Lato::Dx), "a\nB\nin più\nc\n");
        f.togli();
        assert_eq!(testo(&f, Lato::Sx), "b\nc\n");
        while f.c.si_annulla() {
            f.annulla();
        }
        assert_eq!((testo(&f, Lato::Sx), testo(&f, Lato::Dx)), ("a\nb\nc\n".into(), "a\nc\n".into()));
        assert!(!f.da_salvare());
    }

    #[test]
    fn i_pezzi_e_la_mappa() {
        let p = |s: &str| s.replace('\u{a0}', "_");
        let niente = Tratti::new();
        let v = pezzi("è una prova", &[3..6, 7..12], &niente, 0);
        let v: Vec<_> = v.iter().map(|x| (p(&x.testo), x.diverso)).collect();
        assert_eq!(v, [("è_".into(), false), ("una".into(), true), ("_".into(), false), ("prova".into(), true)]);
        assert_eq!(p(&pezzi("a\tb", &[], &niente, 1)[0].testo), "________b");
        assert!(pezzi("abc", &[0..3], &niente, 9).is_empty());
        let parola = Some(Genere::Parola);
        let v = pezzi("let a", &[2..5], &vec![(0..3, Genere::Parola)], 0);
        let v: Vec<_> = v.iter().map(|x| (p(&x.testo), x.diverso, x.genere)).collect();
        assert_eq!(v, [("le".into(), false, parola), ("t".into(), true, parola), ("_a".into(), true, None)]);
        assert_eq!(foglio("a\nb\nc\nd\n", "a\nX\nc\nY\n").mappa(8), [2..4, 6..8]);
        assert!(foglio("", "").mappa(8).is_empty());
    }

    #[test]
    fn i_colori_seguono_le_righe() {
        let mut f = foglio("a\nb\nc\n", "a\nc\n");
        let di = |g| vec![(0..1, g)];
        f.testo_nuovo = false;
        f.colori(Lato::Dx, vec![di(Genere::Parola), di(Genere::Tipo)]);
        f.copia(None, Lato::Sx);
        assert!(f.testo_nuovo && f.tratti(Lato::Dx, 1).is_empty());
        assert_eq!(f.tratti(Lato::Dx, 2), &di(Genere::Tipo));
        f.annulla();
        assert_eq!(f.tratti(Lato::Dx, 1), &di(Genere::Tipo));
        assert!(f.tratti(Lato::Sx, 99).is_empty());
    }

    #[test]
    fn dice_quando_le_differenze_sono_finite() {
        let mut f = foglio("a\nb\nc\nd\n", "A\nb\nC\nd\n");
        // Si apre già sulla prima.
        assert_eq!(f.corrente, Some(0));
        assert!(f.muovi(true));
        assert!(!f.muovi(true));
        assert_eq!(f.corrente, Some(1));
        assert!(f.muovi(false) && !f.muovi(false));
        f.arriva(false);
        assert_eq!((f.corrente, f.cursore.1), (Some(1), 2));
        f.arriva(true);
        assert_eq!((f.corrente, f.cursore.1), (Some(0), 0));
        // Copiata l'ultima non ce ne sono più.
        let mut f = foglio("a\nb\n", "a\nB\n");
        f.copia(None, Lato::Sx);
        assert!(!f.muovi(true));
        // E un file uguale non ne ha.
        let mut f = foglio("a\n", "a\n");
        f.arriva(true);
        assert!(!f.muovi(true) && f.corrente.is_none());
    }

    #[test]
    fn regge_i_file_vuoti() {
        let mut f = foglio("", "");
        for avanti in [true, false] {
            f.muovi(avanti);
        }
        f.vai(Lato::Sx, 9);
        f.togli();
        f.copia(None, Lato::Sx);
        f.comincia();
        f.scrivo.as_mut().unwrap().testo = "x".into();
        f.finisci();
        assert_eq!(testo(&f, Lato::Sx), "x\n");
    }

    #[test]
    fn va_da_una_differenza_all_altra() {
        let tante: String = (0..50).map(|i| format!("{i}\n")).collect();
        let altre = tante.replace("\n20\n", "\nX\n").replace("\n40\n", "\nY\n");
        let mut f = foglio(&tante, &altre);
        assert_eq!(f.cursore.1, 20);
        f.muovi(true);
        assert_eq!(f.cursore.1, 40);
        assert!((f.prima..f.prima + f.quante).contains(&40));
        f.muovi(true);
        assert_eq!(f.cursore.1, 40);
        f.muovi(false);
        assert_eq!(f.cursore.1, 20);
        f.copia(None, Lato::Sx);
        f.muovi(true);
        assert_eq!(f.righe[f.cursore.1].righe, [Some(40), Some(40)]);
    }
}
