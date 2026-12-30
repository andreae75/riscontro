//! I file diversi di due cartelle, uno dopo l'altro: finite le differenze di uno si passa al
//! seguente senza tornare all'elenco.

use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Serie {
    radici: [PathBuf; 2],
    /// Relativi alle due cartelle, nell'ordine in cui si vedevano nell'elenco.
    voci: Vec<PathBuf>,
    qui: usize,
}

impl Serie {
    /// `None` se `qui` non è nell'elenco.
    pub fn nuova(radici: [PathBuf; 2], voci: Vec<PathBuf>, qui: &Path) -> Option<Self> {
        let qui = voci.iter().position(|v| v == qui)?;
        Some(Serie { radici, voci, qui })
    }

    /// Il file che si sta guardando, relativo alle cartelle.
    pub fn voce(&self) -> &Path {
        &self.voci[self.qui]
    }

    pub fn file(&self) -> [PathBuf; 2] {
        self.radici.each_ref().map(|r| r.join(self.voce()))
    }

    /// Quale file è, da 1, e quanti sono.
    pub fn posizione(&self) -> (usize, usize) {
        (self.qui + 1, self.voci.len())
    }

    /// Dove si va; quelli spariti nel frattempo da tutte e due le parti si saltano.
    fn prossimo(&self, avanti: bool) -> Option<usize> {
        let c_e = |i: &usize| self.radici.iter().any(|r| r.join(&self.voci[*i]).is_file());
        if avanti {
            (self.qui + 1..self.voci.len()).find(c_e)
        } else {
            (0..self.qui).rev().find(c_e)
        }
    }

    pub fn ce_n_e(&self, avanti: bool) -> bool {
        self.prossimo(avanti).is_some()
    }

    /// Passa al file seguente, o a quello prima. `false` se non ce ne sono altri.
    pub fn passa(&mut self, avanti: bool) -> bool {
        let i = self.prossimo(avanti);
        self.qui = i.unwrap_or(self.qui);
        i.is_some()
    }

    /// Per darla a un altro Riscontro: i pezzi separati da uno zero, che nei nomi non può esserci.
    /// I nomi che non sono Unicode restano fuori.
    pub fn scrivi(&self) -> Option<String> {
        let mut s = self.voce().to_str()?.to_string();
        for p in &self.radici {
            s.push('\0');
            s.push_str(p.to_str()?);
        }
        for v in self.voci.iter().filter_map(|v| v.to_str()) {
            s.push('\0');
            s.push_str(v);
        }
        Some(s)
    }

    pub fn leggi(testo: &str) -> Option<Self> {
        let mut pezzi = testo.split('\0').map(PathBuf::from);
        let qui = pezzi.next()?;
        let radici = [pezzi.next()?, pezzi.next()?];
        Serie::nuova(radici, pezzi.collect(), &qui)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn passa_da_un_file_all_altro() {
        let p = std::env::temp_dir().join(format!("riscontro-serie-{}", std::process::id()));
        let radici = ["a", "b"].map(|n| p.join(n));
        for r in &radici {
            std::fs::create_dir_all(r).unwrap();
        }
        std::fs::write(radici[0].join("1"), "").unwrap();
        std::fs::write(radici[1].join("3 è"), "").unwrap();
        let voci = ["1", "2", "3 è"].map(PathBuf::from).to_vec();
        assert!(Serie::nuova(radici.clone(), voci.clone(), Path::new("x")).is_none());
        let mut s = Serie::nuova(radici.clone(), voci, Path::new("1")).unwrap();
        assert_eq!(Serie::leggi(&s.scrivi().unwrap()), Some(s.clone()));
        assert!(!s.ce_n_e(false) && !s.passa(false));
        // Il 2 non c'è più.
        assert!(s.passa(true));
        assert_eq!(s.posizione(), (3, 3));
        assert_eq!(s.file()[1], radici[1].join("3 è"));
        assert!(!s.passa(true));
        assert!(s.passa(false));
        assert_eq!(s.posizione(), (1, 3));
        assert!(Serie::leggi("").is_none());
        std::fs::remove_dir_all(p).unwrap();
    }
}
