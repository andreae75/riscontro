//! Le poche scelte che Riscontro ricorda, in `riscontro/impostazioni.ini`.

use rustbox::impostazioni::Ini;

use crate::Opzioni;
use crate::cartelle::{Esclusioni, Ignora};

/// I nomi che nel confronto delle cartelle si saltano, se nel file non c'è scritto altro.
pub const ESCLUDI: &str = ".git;.svn;.hg";

fn ini() -> Ini {
    Ini::di("riscontro", "Riscontro")
}

pub fn opzioni() -> Opzioni {
    let i = ini();
    Opzioni {
        ignora_spazi: i.sì_o_no("ignora_spazi", false),
        ignora_maiuscole: i.sì_o_no("ignora_maiuscole", false),
    }
}

pub fn ricorda_opzioni(o: Opzioni) {
    let mut i = ini();
    i.scrivi_sì_o_no("ignora_spazi", o.ignora_spazi);
    i.scrivi_sì_o_no("ignora_maiuscole", o.ignora_maiuscole);
    // Se non si può scrivere si perde solo la scelta.
    let _ = i.salva();
}

/// Che cosa non conta nel confronto delle cartelle: spazi e maiuscole sono le stesse scelte dei file.
pub fn ignora() -> Ignora {
    Ignora { a_capo: ini().sì_o_no("ignora_a_capo", false), testo: opzioni() }
}

pub fn ricorda_ignora(g: Ignora) {
    ricorda_opzioni(g.testo);
    let mut i = ini();
    i.scrivi_sì_o_no("ignora_a_capo", g.a_capo);
    let _ = i.salva();
}

pub fn mostra_uguali() -> bool {
    ini().sì_o_no("mostra_uguali", false)
}

pub fn ricorda_mostra_uguali(si: bool) {
    let mut i = ini();
    i.scrivi_sì_o_no("mostra_uguali", si);
    let _ = i.salva();
}

/// Si sceglie in Plancia; le finestre la rileggono quando tornano davanti.
pub fn colora_codice() -> bool {
    ini().sì_o_no("colora_codice", true)
}

pub fn esclusioni() -> Esclusioni {
    Esclusioni::leggi(ini().leggi("escludi").unwrap_or(ESCLUDI))
}
