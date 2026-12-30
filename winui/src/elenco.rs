//! Il confronto di due cartelle: le voci, quelle scelte, e la copia da una parte all'altra.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use riscontro_nucleo::cartelle::{Avanzamento, Elenco, Ignora, Stato, Voce, riguarda};
use riscontro_nucleo::{Lato, Serie, impostazioni, scrivi};

use crate::sistema;

pub struct Cartelle {
    pub cartelle: [PathBuf; 2],
    pub voci: Vec<Voce>,
    pub esclusi: usize,
    pub mostra_uguali: bool,
    pub ignora: Ignora,
    /// Le voci che si vedono: posizioni in `voci`.
    pub viste: Vec<usize>,
    pub prima: usize,
    pub quante: usize,
    /// Posizioni in `viste`.
    pub cursore: usize,
    ancora: usize,
    pub scelte: BTreeSet<usize>,
    /// Il confronto in corso.
    pub lavoro: Option<Arc<Avanzamento>>,
    pub copio: bool,
    /// I file aperti da qui in altre finestre; lo riempie anche chi ascolta quelle finestre.
    pub aperti: Arc<Mutex<BTreeSet<PathBuf>>>,
}

/// Com'è andata una copia.
#[derive(Clone, Debug, Default)]
pub struct Copiati {
    pub fatti: Vec<PathBuf>,
    /// Da sovrascrivere, ma senza Cestino: si chiede di nuovo.
    pub senza: Vec<(PathBuf, bool)>,
    pub errori: Vec<(PathBuf, String)>,
}

/// Copia le voci; `true` accanto a quelle che dall'altra parte ci sono già.
pub fn copia(mia: &Path, sua: &Path, lavori: Vec<(PathBuf, bool)>, cestino: bool) -> Copiati {
    let mut c = Copiati::default();
    for (p, c_e) in lavori {
        let arrivo = sua.join(&p);
        if c_e && cestino && !sistema::cestina(&arrivo) {
            c.senza.push((p, true));
            continue;
        }
        match scrivi::copia(&mia.join(&p), &arrivo) {
            Ok(()) => c.fatti.push(p),
            Err(e) => c.errori.push((p, e.to_string())),
        }
    }
    c
}

impl Cartelle {
    pub fn nuove(sx: PathBuf, dx: PathBuf, quante: usize) -> Self {
        Cartelle {
            cartelle: [sx, dx],
            voci: Vec::new(),
            esclusi: 0,
            mostra_uguali: impostazioni::mostra_uguali(),
            ignora: impostazioni::ignora(),
            viste: Vec::new(),
            prima: 0,
            quante,
            cursore: 0,
            ancora: 0,
            scelte: BTreeSet::new(),
            lavoro: None,
            copio: false,
            aperti: Arc::default(),
        }
    }

    pub fn riempi(&mut self, e: Elenco) {
        self.voci = e.voci;
        self.esclusi = e.esclusi;
        self.filtra();
    }

    /// Rifà l'elenco di quelle che si vedono; le scelte ricominciano.
    pub fn filtra(&mut self) {
        self.viste = (0..self.voci.len())
            .filter(|i| self.mostra_uguali || !self.voci[*i].stato.uguale())
            .collect();
        self.scelte.clear();
        self.cursore = self.cursore.min(self.viste.len().saturating_sub(1));
        self.ancora = self.cursore;
        self.scorri_a(self.prima);
    }

    pub fn scorri_a(&mut self, prima: usize) {
        self.prima = prima.min(self.viste.len().saturating_sub(self.quante));
    }

    pub fn scorri(&mut self, di: isize) {
        self.scorri_a(self.prima.saturating_add_signed(di));
    }

    /// Clic o frecce: Ctrl aggiunge e toglie, Maiusc sceglie fino a qui.
    pub fn scegli(&mut self, riga: usize, ctrl: bool, maiusc: bool) {
        if self.viste.is_empty() {
            return;
        }
        let riga = riga.min(self.viste.len() - 1);
        self.cursore = riga;
        if maiusc {
            self.scelte = (self.ancora.min(riga)..=self.ancora.max(riga)).collect();
        } else {
            self.ancora = riga;
            if !ctrl {
                self.scelte.clear();
                self.scelte.insert(riga);
            } else if !self.scelte.remove(&riga) {
                self.scelte.insert(riga);
            }
        }
        if riga < self.prima {
            self.prima = riga;
        } else if riga >= self.prima + self.quante {
            self.scorri_a(riga + 1 - self.quante);
        }
    }

    /// La prossima voce diversa, o quella prima, tra quelle che si vedono.
    pub fn diversa(&self, avanti: bool) -> Option<usize> {
        let si = |r: &usize| !self.voci[self.viste[*r]].stato.uguale();
        if avanti {
            // Appena aperto l'elenco non c'è niente di scelto: si parte dalla prima.
            let da = self.cursore + usize::from(!self.scelte.is_empty());
            (da..self.viste.len()).find(si)
        } else {
            (0..self.cursore.min(self.viste.len())).rev().find(si)
        }
    }

    pub fn scegli_tutto(&mut self) {
        self.scelte = (0..self.viste.len()).collect();
    }

    /// Le voci scelte che da una parte ci sono e dall'altra no, o sono diverse.
    pub fn da_copiare(&self, da: Lato) -> Vec<(PathBuf, bool)> {
        let solo_mia = if da == Lato::Sx { Stato::SoloSx } else { Stato::SoloDx };
        self.scelte
            .iter()
            .filter_map(|i| self.voci.get(*self.viste.get(*i)?))
            .filter(|v| v.stato == Stato::Diverso || v.stato == solo_mia)
            .map(|v| (v.percorso.clone(), v.stato == Stato::Diverso))
            .collect()
    }

    /// La voce del cursore, da aprire in un'altra finestra insieme agli altri file diversi.
    pub fn apri(&mut self) -> Option<Serie> {
        let v = self.voci.get(*self.viste.get(self.cursore)?)?;
        if v.cartella {
            return None;
        }
        let voci = self
            .viste
            .iter()
            .map(|i| &self.voci[*i])
            .filter(|x| !x.cartella && (!x.stato.uguale() || x.percorso == v.percorso))
            .map(|x| x.percorso.clone())
            .collect();
        self.aperti.lock().unwrap_or_else(|e| e.into_inner()).insert(v.percorso.clone());
        Serie::nuova(self.cartelle.clone(), voci, &v.percorso)
    }

    /// Tornando qui dai file aperti: sono cambiati?
    pub fn riguarda_aperti(&mut self) {
        // Le finestre dei file possono essere ancora aperte: si riguardano a ogni ritorno.
        let aperti = self.aperti.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.riguarda(aperti.iter(), false);
    }

    /// Rifà alcune voci. Una cartella appena copiata tutta intera è uguale.
    pub fn riguarda<'a>(&mut self, quali: impl Iterator<Item = &'a PathBuf>, copiate: bool) {
        let mut cambiato = false;
        for p in quali {
            let Some(i) = self.voci.iter().position(|v| v.percorso == *p) else { continue };
            let nuova = riguarda(&self.cartelle[0], &self.cartelle[1], p, self.ignora);
            match nuova {
                Some(mut v) => {
                    if copiate && v.cartella {
                        v.stato = Stato::Uguale;
                    }
                    cambiato |= v.stato != self.voci[i].stato;
                    self.voci[i] = v;
                }
                None => {
                    self.voci.remove(i);
                    cambiato = true;
                }
            }
        }
        // Le scelte si perdono solo se l'elenco è cambiato davvero.
        if cambiato {
            self.filtra();
        }
    }
}
