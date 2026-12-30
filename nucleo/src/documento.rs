//! Un file di testo diviso in righe. Ogni riga ricorda il suo a capo e il file la sua
//! codifica: salvando, quello che non si è toccato torna identico, byte per byte.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use encoding_rs::{EncoderResult, WINDOWS_1252};

use crate::scrivi;

/// Oltre questa misura non si apre come testo.
const MASSIMO: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codifica {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl Codifica {
    pub fn nome(self) -> &'static str {
        match self {
            Codifica::Utf8 => "UTF-8",
            Codifica::Utf8Bom => "UTF-8 BOM",
            Codifica::Utf16Le => "UTF-16 LE",
            Codifica::Utf16Be => "UTF-16 BE",
            Codifica::Windows1252 => "Windows-1252",
        }
    }
}

/// Come finisce una riga.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fine {
    /// Solo l'ultima riga può non avere l'a capo.
    Niente,
    Lf,
    CrLf,
    Cr,
    /// Il separatore di paragrafo di Unicode: GTK va a capo anche lì, e i conti devono tornare.
    Paragrafo,
}

impl Fine {
    fn testo(self) -> &'static str {
        match self {
            Fine::Niente => "",
            Fine::Lf => "\n",
            Fine::CrLf => "\r\n",
            Fine::Cr => "\r",
            Fine::Paragrafo => "\u{2029}",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Riga {
    pub testo: String,
    pub fine: Fine,
}

#[derive(Debug)]
pub enum ErroreApri {
    /// Non è testo: si può solo dire se è uguale o diverso.
    Binario,
    TroppoGrande,
    Io(io::Error),
}

#[derive(Debug)]
pub enum ErroreSalva {
    /// Qualcun altro ha scritto il file dopo che l'abbiamo letto.
    CambiatoSuDisco,
    /// La codifica del file non ha questo carattere.
    NonScrivibile(char),
    Io(io::Error),
}

/// Misura e data: se cambiano, il file è stato toccato da altri. `None`: il file non c'è.
type Impronta = Option<(u64, Option<SystemTime>)>;

fn impronta(percorso: &Path) -> Impronta {
    std::fs::metadata(percorso).ok().map(|m| (m.len(), m.modified().ok()))
}

#[derive(Clone, Debug)]
pub struct Documento {
    pub percorso: PathBuf,
    pub codifica: Codifica,
    pub righe: Vec<Riga>,
    impronta: Impronta,
}

/// Divide un testo in righe. L'a capo finale non crea una riga vuota in più.
pub(crate) fn dividi(testo: &str) -> Vec<Riga> {
    let mut righe = Vec::new();
    let mut resto = testo;
    while let Some(i) = resto.find(['\n', '\r', '\u{2029}']) {
        let fine = match &resto[i..] {
            r if r.starts_with("\r\n") => Fine::CrLf,
            r if r.starts_with('\n') => Fine::Lf,
            r if r.starts_with('\r') => Fine::Cr,
            _ => Fine::Paragrafo,
        };
        righe.push(Riga { testo: resto[..i].into(), fine });
        resto = &resto[i + fine.testo().len()..];
    }
    if !resto.is_empty() {
        righe.push(Riga { testo: resto.into(), fine: Fine::Niente });
    }
    righe
}

fn decodifica(byte: &[u8]) -> Option<(Cow<'_, str>, Codifica)> {
    let da_utf16 = |b: &[u8], unisci: fn([u8; 2]) -> u16| {
        let coppie = b.chunks_exact(2);
        if !coppie.remainder().is_empty() {
            return None;
        }
        let unita: Vec<u16> = coppie.map(|c| unisci([c[0], c[1]])).collect();
        String::from_utf16(&unita).ok().map(Cow::Owned)
    };
    let (testo, codifica) = if let Some(b) = byte.strip_prefix(b"\xEF\xBB\xBF") {
        (Cow::Borrowed(std::str::from_utf8(b).ok()?), Codifica::Utf8Bom)
    } else if let Some(b) = byte.strip_prefix(b"\xFF\xFE") {
        (da_utf16(b, u16::from_le_bytes)?, Codifica::Utf16Le)
    } else if let Some(b) = byte.strip_prefix(b"\xFE\xFF") {
        (da_utf16(b, u16::from_be_bytes)?, Codifica::Utf16Be)
    } else if let Ok(s) = std::str::from_utf8(byte) {
        (Cow::Borrowed(s), Codifica::Utf8)
    } else {
        (WINDOWS_1252.decode_without_bom_handling(byte).0, Codifica::Windows1252)
    };
    (!testo.contains('\0')).then_some((testo, codifica))
}

impl Documento {
    /// Un documento vuoto che nascerà al primo salvataggio: serve quando un file c'è da una parte sola.
    pub fn vuoto(percorso: impl Into<PathBuf>, codifica: Codifica) -> Self {
        let percorso = percorso.into();
        Documento { impronta: impronta(&percorso), percorso, codifica, righe: Vec::new() }
    }

    pub fn apri(percorso: &Path) -> Result<Self, ErroreApri> {
        // L'impronta si prende prima di leggere: un cambiamento nel frattempo si nota al salvataggio.
        let impronta = impronta(percorso);
        if impronta.is_some_and(|(misura, _)| misura > MASSIMO) {
            return Err(ErroreApri::TroppoGrande);
        }
        let byte = std::fs::read(percorso).map_err(ErroreApri::Io)?;
        let (testo, codifica) = decodifica(&byte).ok_or(ErroreApri::Binario)?;
        Ok(Documento { percorso: percorso.into(), codifica, righe: dividi(&testo), impronta })
    }

    /// Il testo con tutti gli a capo semplici, per le finestre: la riga `i` qui è la riga `i` là.
    pub fn testo_semplice(&self) -> String {
        let mut s = String::new();
        for r in &self.righe {
            s.push_str(&r.testo);
            if r.fine != Fine::Niente {
                s.push('\n');
            }
        }
        s
    }

    /// L'a capo più usato nel file; `None` se non ce n'è nemmeno uno.
    pub fn fine_prevalente(&self) -> Option<Fine> {
        [Fine::Lf, Fine::CrLf, Fine::Cr, Fine::Paragrafo]
            .into_iter()
            .map(|f| (f, self.righe.iter().filter(|r| r.fine == f).count()))
            .filter(|&(_, n)| n > 0)
            // `max_by_key` tiene l'ultimo a parità: rovesciando vince il primo.
            .rev()
            .max_by_key(|&(_, n)| n)
            .map(|(f, _)| f)
    }

    /// Come «UTF-8 · CRLF», per la barra di stato.
    pub fn formato(&self) -> String {
        let mut usate: Vec<&str> = Vec::new();
        for r in &self.righe {
            let nome = match r.fine {
                Fine::Niente | Fine::Paragrafo => continue,
                Fine::Lf => "LF",
                Fine::CrLf => "CRLF",
                Fine::Cr => "CR",
            };
            if !usate.contains(&nome) {
                usate.push(nome);
            }
        }
        if usate.is_empty() {
            return self.codifica.nome().into();
        }
        format!("{} · {}", self.codifica.nome(), usate.join("+"))
    }

    fn byte(&self) -> Result<Vec<u8>, char> {
        let mut testo = String::new();
        for r in &self.righe {
            testo.push_str(&r.testo);
            testo.push_str(r.fine.testo());
        }
        Ok(match self.codifica {
            Codifica::Utf8 => testo.into_bytes(),
            Codifica::Utf8Bom => [b"\xEF\xBB\xBF", testo.as_bytes()].concat(),
            Codifica::Utf16Le => std::iter::once(0xFEFF)
                .chain(testo.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect(),
            Codifica::Utf16Be => std::iter::once(0xFEFF)
                .chain(testo.encode_utf16())
                .flat_map(u16::to_be_bytes)
                .collect(),
            Codifica::Windows1252 => {
                // Un byte per carattere, quindi lo spazio basta sempre.
                let mut b = vec![0; testo.len() + 16];
                let (esito, _, scritti) = WINDOWS_1252
                    .new_encoder()
                    .encode_from_utf8_without_replacement(&testo, &mut b, true);
                if let EncoderResult::Unmappable(c) = esito {
                    return Err(c);
                }
                b.truncate(scritti);
                b
            }
        })
    }

    /// Salva. Con `forza` scrive anche sopra un file cambiato da altri.
    pub fn salva(&mut self, forza: bool) -> Result<(), ErroreSalva> {
        let byte = self.byte().map_err(ErroreSalva::NonScrivibile)?;
        if !forza && impronta(&self.percorso) != self.impronta {
            return Err(ErroreSalva::CambiatoSuDisco);
        }
        scrivi::scrivi(&self.percorso, &byte).map_err(ErroreSalva::Io)?;
        self.impronta = impronta(&self.percorso);
        Ok(())
    }

    /// Qualcun altro ha scritto (o tolto) il file da quando l'abbiamo letto?
    pub fn cambiato_su_disco(&self) -> bool {
        impronta(&self.percorso) != self.impronta
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn giro(byte: &[u8]) -> Codifica {
        let (testo, codifica) = decodifica(byte).unwrap();
        let d = Documento {
            percorso: PathBuf::new(),
            codifica,
            righe: dividi(&testo),
            impronta: None,
        };
        assert_eq!(d.byte().unwrap(), byte);
        codifica
    }

    #[test]
    fn quello_che_non_si_tocca_torna_identico() {
        assert_eq!(giro(b""), Codifica::Utf8);
        assert_eq!(giro("perché\r\nno\nsì\rfine\u{2029}\n\n".as_bytes()), Codifica::Utf8);
        assert_eq!(giro(b"\xEF\xBB\xBFa\r\nb"), Codifica::Utf8Bom);
        assert_eq!(giro(b"\xFF\xFEa\0\r\0\n\0\x3D\xD8\0\xDE"), Codifica::Utf16Le);
        assert_eq!(giro(b"\xFE\xFF\0a\0\n"), Codifica::Utf16Be);
        // Tutti i byte meno lo zero, anche quelli che Windows-1252 non definisce.
        let tutti: Vec<u8> = (1..=255).collect();
        assert_eq!(giro(&tutti), Codifica::Windows1252);
    }

    #[test]
    fn riconosce_i_binari() {
        assert!(decodifica(b"a\0b").is_none());
        assert!(decodifica(b"\x89PNG\r\n\x1a\n\0\0").is_none());
        assert!(decodifica(b"\xFF\xFEa").is_none());
    }

    #[test]
    fn un_carattere_che_la_codifica_non_ha_non_si_scrive() {
        let d = Documento {
            percorso: PathBuf::new(),
            codifica: Codifica::Windows1252,
            righe: dividi("costa 3 € → caro"),
            impronta: None,
        };
        assert_eq!(d.byte(), Err('→'));
    }
}
