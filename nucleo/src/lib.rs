//! La parte comune di Riscontro: legge i file senza cambiarne codifica e a capo, trova le
//! differenze, le copia da una parte all'altra con annulla e ripeti, salva, e confronta
//! le cartelle. Le finestre (GTK4 su Linux, WinUI su Windows) mostrano e basta.

pub mod cartelle;
mod confronto;
mod documento;
pub mod impostazioni;
pub mod lingua;
pub mod riga;
pub mod scrivi;
mod serie;
pub mod sintassi;

pub use confronto::{Affiancata, Blocco, Cambio, Confronto, Esito, Opzioni, parole};
pub use documento::{Codifica, Documento, ErroreApri, ErroreSalva, Fine, Riga};
pub use lingua::{Testo, t};
pub use serie::Serie;

/// Le due parti del confronto.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Lato {
    Sx,
    Dx,
}

impl Lato {
    pub const TUTTI: [Lato; 2] = [Lato::Sx, Lato::Dx];

    pub fn altro(self) -> Lato {
        match self {
            Lato::Sx => Lato::Dx,
            Lato::Dx => Lato::Sx,
        }
    }

    pub fn i(self) -> usize {
        self as usize
    }
}
