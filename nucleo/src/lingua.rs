//! I testi dell'interfaccia nelle sei lingue di Rustbox. La lingua la sceglie
//! `rustbox::lingua` (Plancia o il sistema).

pub use rustbox::{Lingua, lingua};

use crate::Serie;
use crate::cartelle::Stato;

macro_rules! testi {
    ($($nome:ident: $it:literal, $en:literal, $de:literal, $es:literal, $fr:literal, $pt:literal;)*) => {
        /// Ogni testo dell'interfaccia ha una voce qui.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Testo { $($nome,)* }

        /// Nell'ordine di `rustbox::TUTTE`: it, en, de, es, fr, pt.
        fn tabella(testo: Testo) -> [&'static str; 6] {
            match testo { $(Testo::$nome => [$it, $en, $de, $es, $fr, $pt],)* }
        }
    };
}

testi! {
    Invito: "Che cosa vuoi confrontare?", "What do you want to compare?", "Was möchten Sie vergleichen?", "¿Qué quieres comparar?", "Que voulez-vous comparer ?", "O que quer comparar?";
    Trascina: "Scegli o trascina qui due file, oppure due cartelle.", "Choose or drop here two files, or two folders.", "Zwei Dateien oder zwei Ordner auswählen oder hierher ziehen.", "Elige o arrastra aquí dos archivos o dos carpetas.", "Choisissez ou déposez ici deux fichiers ou deux dossiers.", "Escolha ou arraste para aqui dois ficheiros ou duas pastas.";
    Aiuto: "Uso:\n  riscontro             apre la finestra per scegliere che cosa confrontare\n  riscontro A B         apre la finestra su due file o due cartelle\n  riscontro --diff A B  scrive le differenze nel terminale, senza finestra\n    --ignore-eol          con --diff: ignora gli a capo\n    --ignore-space        con --diff: ignora spazi e tab\n    --ignore-case         con --diff: ignora le maiuscole\n  riscontro --help      mostra questo aiuto\n  riscontro --version   mostra la versione\n\n--diff esce con 0 se sono uguali, 1 se sono diversi, 2 se c'è un errore.", "Usage:\n  riscontro             opens the window to choose what to compare\n  riscontro A B         opens the window on two files or two folders\n  riscontro --diff A B  prints the differences in the terminal, no window\n    --ignore-eol          with --diff: ignores line endings\n    --ignore-space        with --diff: ignores spaces and tabs\n    --ignore-case         with --diff: ignores case\n  riscontro --help      shows this help\n  riscontro --version   shows the version\n\n--diff exits with 0 if they are the same, 1 if they differ, 2 on error.", "Aufruf:\n  riscontro             öffnet das Fenster zur Auswahl\n  riscontro A B         öffnet das Fenster mit zwei Dateien oder Ordnern\n  riscontro --diff A B  schreibt die Unterschiede ins Terminal, ohne Fenster\n    --ignore-eol          mit --diff: ignoriert Zeilenenden\n    --ignore-space        mit --diff: ignoriert Leerzeichen und Tabs\n    --ignore-case         mit --diff: ignoriert Groß-/Kleinschreibung\n  riscontro --help      zeigt diese Hilfe\n  riscontro --version   zeigt die Version\n\n--diff endet mit 0 bei Gleichheit, 1 bei Unterschieden, 2 bei Fehlern.", "Uso:\n  riscontro             abre la ventana para elegir qué comparar\n  riscontro A B         abre la ventana con dos archivos o dos carpetas\n  riscontro --diff A B  escribe las diferencias en el terminal, sin ventana\n    --ignore-eol          con --diff: ignora los fines de línea\n    --ignore-space        con --diff: ignora espacios y tabuladores\n    --ignore-case         con --diff: ignora las mayúsculas\n  riscontro --help      muestra esta ayuda\n  riscontro --version   muestra la versión\n\n--diff sale con 0 si son iguales, 1 si son distintos, 2 si hay un error.", "Utilisation :\n  riscontro             ouvre la fenêtre pour choisir quoi comparer\n  riscontro A B         ouvre la fenêtre sur deux fichiers ou deux dossiers\n  riscontro --diff A B  écrit les différences dans le terminal, sans fenêtre\n    --ignore-eol          avec --diff : ignore les fins de ligne\n    --ignore-space        avec --diff : ignore espaces et tabulations\n    --ignore-case         avec --diff : ignore la casse\n  riscontro --help      affiche cette aide\n  riscontro --version   affiche la version\n\n--diff renvoie 0 si identiques, 1 si différents, 2 en cas d'erreur.", "Uso:\n  riscontro             abre a janela para escolher o que comparar\n  riscontro A B         abre a janela com dois ficheiros ou duas pastas\n  riscontro --diff A B  escreve as diferenças no terminal, sem janela\n    --ignore-eol          com --diff: ignora os fins de linha\n    --ignore-space        com --diff: ignora espaços e tabulações\n    --ignore-case         com --diff: ignora maiúsculas\n  riscontro --help      mostra esta ajuda\n  riscontro --version   mostra a versão\n\n--diff termina com 0 se são iguais, 1 se são diferentes, 2 em caso de erro.";
    OpzioneIgnota: "Opzione sconosciuta: {}", "Unknown option: {}", "Unbekannte Option: {}", "Opción desconocida: {}", "Option inconnue : {}", "Opção desconhecida: {}";
    Sinistra: "Sinistra", "Left", "Links", "Izquierda", "Gauche", "Esquerda";
    Destra: "Destra", "Right", "Rechts", "Derecha", "Droite", "Direita";
    File: "File…", "File…", "Datei…", "Archivo…", "Fichier…", "Ficheiro…";
    Cartella: "Cartella…", "Folder…", "Ordner…", "Carpeta…", "Dossier…", "Pasta…";
    Confronta: "Confronta", "Compare", "Vergleichen", "Comparar", "Comparer", "Comparar";
    Scambia: "Scambia i lati", "Swap sides", "Seiten tauschen", "Intercambiar los lados", "Échanger les côtés", "Trocar os lados";
    Nuovo: "Nuovo confronto (Ctrl+N)", "New comparison (Ctrl+N)", "Neuer Vergleich (Strg+N)", "Nueva comparación (Ctrl+N)", "Nouvelle comparaison (Ctrl+N)", "Nova comparação (Ctrl+N)";
    Precedente: "Differenza precedente (Alt+↑)", "Previous difference (Alt+↑)", "Vorheriger Unterschied (Alt+↑)", "Diferencia anterior (Alt+↑)", "Différence précédente (Alt+↑)", "Diferença anterior (Alt+↑)";
    Successiva: "Differenza successiva (Alt+↓)", "Next difference (Alt+↓)", "Nächster Unterschied (Alt+↓)", "Diferencia siguiente (Alt+↓)", "Différence suivante (Alt+↓)", "Diferença seguinte (Alt+↓)";
    CopiaDx: "Copia a destra (Alt+→)", "Copy to the right (Alt+→)", "Nach rechts kopieren (Alt+→)", "Copiar a la derecha (Alt+→)", "Copier à droite (Alt+→)", "Copiar para a direita (Alt+→)";
    CopiaSx: "Copia a sinistra (Alt+←)", "Copy to the left (Alt+←)", "Nach links kopieren (Alt+←)", "Copiar a la izquierda (Alt+←)", "Copier à gauche (Alt+←)", "Copiar para a esquerda (Alt+←)";
    TuttoDx: "Copia tutte le differenze a destra", "Copy all differences to the right", "Alle Unterschiede nach rechts kopieren", "Copiar todas las diferencias a la derecha", "Copier toutes les différences à droite", "Copiar todas as diferenças para a direita";
    TuttoSx: "Copia tutte le differenze a sinistra", "Copy all differences to the left", "Alle Unterschiede nach links kopieren", "Copiar todas las diferencias a la izquierda", "Copier toutes les différences à gauche", "Copiar todas as diferenças para a esquerda";
    Annulla: "Annulla (Ctrl+Z)", "Undo (Ctrl+Z)", "Rückgängig (Strg+Z)", "Deshacer (Ctrl+Z)", "Annuler (Ctrl+Z)", "Anular (Ctrl+Z)";
    Ripeti: "Ripeti (Ctrl+Y)", "Redo (Ctrl+Y)", "Wiederholen (Strg+Y)", "Rehacer (Ctrl+Y)", "Rétablir (Ctrl+Y)", "Refazer (Ctrl+Y)";
    Salva: "Salva (Ctrl+S)", "Save (Ctrl+S)", "Speichern (Strg+S)", "Guardar (Ctrl+S)", "Enregistrer (Ctrl+S)", "Guardar (Ctrl+S)";
    Ricarica: "Ricarica (F5)", "Reload (F5)", "Neu laden (F5)", "Recargar (F5)", "Recharger (F5)", "Recarregar (F5)";
    Opzioni: "Opzioni", "Options", "Optionen", "Opciones", "Options", "Opções";
    FileDiN: "file {} di {}", "file {} of {}", "Datei {} von {}", "archivo {} de {}", "fichier {} sur {}", "ficheiro {} de {}";
    IgnoraACapo: "Ignora gli a capo (LF/CRLF)", "Ignore line endings (LF/CRLF)", "Zeilenenden ignorieren (LF/CRLF)", "Ignorar los fines de línea (LF/CRLF)", "Ignorer les fins de ligne (LF/CRLF)", "Ignorar os fins de linha (LF/CRLF)";
    IgnoraSpazi: "Ignora gli spazi", "Ignore whitespace", "Leerraum ignorieren", "Ignorar los espacios", "Ignorer les espaces", "Ignorar os espaços";
    IgnoraMaiuscole: "Ignora maiuscole e minuscole", "Ignore case", "Groß-/Kleinschreibung ignorieren", "Ignorar mayúsculas y minúsculas", "Ignorer la casse", "Ignorar maiúsculas e minúsculas";
    MostraUguali: "Mostra anche i file uguali", "Show identical files too", "Auch gleiche Dateien zeigen", "Mostrar también los archivos iguales", "Afficher aussi les fichiers identiques", "Mostrar também os ficheiros iguais";
    Uguali: "Identici", "Identical", "Identisch", "Idénticos", "Identiques", "Idênticos";
    CambiaFormato: "Stesso testo, ma cambiano gli a capo o la codifica", "Same text, but line endings or encoding differ", "Gleicher Text, aber andere Zeilenenden oder Kodierung", "Mismo texto, pero cambian los saltos de línea o la codificación", "Même texte, mais fins de ligne ou encodage différents", "Mesmo texto, mas mudam as quebras de linha ou a codificação";
    UgualiIgnorando: "Uguali, a parte quello che stai ignorando", "Equal, apart from what you are ignoring", "Gleich, abgesehen vom Ignorierten", "Iguales, salvo lo que estás ignorando", "Identiques, hormis ce que vous ignorez", "Iguais, exceto o que está a ignorar";
    UnaDifferenza: "1 differenza", "1 difference", "1 Unterschied", "1 diferencia", "1 différence", "1 diferença";
    NDifferenze: "{} differenze", "{} differences", "{} Unterschiede", "{} diferencias", "{} différences", "{} diferenças";
    DiN: "Differenza {} di {}", "Difference {} of {}", "Unterschied {} von {}", "Diferencia {} de {}", "Différence {} sur {}", "Diferença {} de {}";
    BinariUguali: "I due file sono identici.", "The two files are identical.", "Die beiden Dateien sind identisch.", "Los dos archivos son idénticos.", "Les deux fichiers sont identiques.", "Os dois ficheiros são idênticos.";
    BinariDiversi: "I due file sono diversi.", "The two files are different.", "Die beiden Dateien sind verschieden.", "Los dos archivos son diferentes.", "Les deux fichiers sont différents.", "Os dois ficheiros são diferentes.";
    NonTesto: "Non sono file di testo, o sono troppo grandi: si può dire solo se sono uguali.", "They are not text files, or are too large: only equality can be checked.", "Keine Textdateien oder zu groß: Es lässt sich nur sagen, ob sie gleich sind.", "No son archivos de texto o son demasiado grandes: solo se puede decir si son iguales.", "Ce ne sont pas des fichiers texte, ou ils sont trop grands : on peut seulement dire s’ils sont identiques.", "Não são ficheiros de texto, ou são demasiado grandes: só se pode dizer se são iguais.";
    FileECartella: "Da una parte c'è un file e dall'altra una cartella.", "One side is a file and the other is a folder.", "Auf einer Seite ist eine Datei, auf der anderen ein Ordner.", "En un lado hay un archivo y en el otro una carpeta.", "D’un côté il y a un fichier, de l’autre un dossier.", "De um lado há um ficheiro e do outro uma pasta.";
    NonEsiste: "Non esiste: {}", "Does not exist: {}", "Existiert nicht: {}", "No existe: {}", "N’existe pas : {}", "Não existe: {}";
    NonSiApre: "Non si apre", "Cannot open", "Lässt sich nicht öffnen", "No se puede abrir", "Impossible d’ouvrir", "Não é possível abrir";
    NonSalvato: "Non salvato", "Not saved", "Nicht gespeichert", "No guardado", "Non enregistré", "Não guardado";
    NonScrivibile: "La codifica {} non ha il carattere «{}».", "The {} encoding has no character “{}”.", "Die Kodierung {} kennt das Zeichen „{}“ nicht.", "La codificación {} no tiene el carácter «{}».", "L’encodage {} n’a pas le caractère « {} ».", "A codificação {} não tem o carácter «{}».";
    CambiatoSuDisco: "Il file è cambiato sul disco", "The file has changed on disk", "Die Datei wurde auf dem Datenträger geändert", "El archivo ha cambiado en el disco", "Le fichier a changé sur le disque", "O ficheiro mudou no disco";
    CambiatoDettaglio: "Un altro programma ha scritto {} dopo che l'hai aperto. Salvando, quelle modifiche si perdono.", "Another program wrote {} after you opened it. Saving will discard those changes.", "Ein anderes Programm hat {} nach dem Öffnen geändert. Beim Speichern gehen diese Änderungen verloren.", "Otro programa ha escrito {} después de que lo abrieras. Al guardar se perderán esos cambios.", "Un autre programme a modifié {} après son ouverture. L’enregistrement effacera ces modifications.", "Outro programa escreveu {} depois de o abrir. Ao guardar, essas alterações perdem-se.";
    Sovrascrivi: "Sovrascrivi", "Overwrite", "Überschreiben", "Sobrescribir", "Écraser", "Substituir";
    NonFarlo: "Annulla", "Cancel", "Abbrechen", "Cancelar", "Annuler", "Cancelar";
    SalvareModifiche: "Salvare le modifiche?", "Save changes?", "Änderungen speichern?", "¿Guardar los cambios?", "Enregistrer les modifications ?", "Guardar as alterações?";
    SalvareDettaglio: "Se non le salvi, vanno perse.", "If you don't save them, they will be lost.", "Ohne Speichern gehen sie verloren.", "Si no los guardas, se perderán.", "Sans enregistrement, elles seront perdues.", "Se não as guardar, perdem-se.";
    SalvaBottone: "Salva", "Save", "Speichern", "Guardar", "Enregistrer", "Guardar";
    NonSalvare: "Non salvare", "Don't save", "Nicht speichern", "No guardar", "Ne pas enregistrer", "Não guardar";
    Confronto: "Confronto le cartelle…", "Comparing the folders…", "Ordner werden verglichen…", "Comparando las carpetas…", "Comparaison des dossiers…", "A comparar as pastas…";
    NVisti: "{} file guardati", "{} files checked", "{} Dateien geprüft", "{} archivos revisados", "{} fichiers vérifiés", "{} ficheiros verificados";
    Nome: "Nome", "Name", "Name", "Nombre", "Nom", "Nome";
    Stato: "Stato", "Status", "Status", "Estado", "État", "Estado";
    StatoUguale: "Uguale", "Identical", "Gleich", "Igual", "Identique", "Igual";
    StatoIgnorando: "Uguale, ignorando", "Same, ignoring", "Gleich, ignorierend", "Igual, ignorando", "Identique, en ignorant", "Igual, ignorando";
    StatoDiverso: "Diverso", "Different", "Verschieden", "Diferente", "Différent", "Diferente";
    StatoSoloSx: "Solo a sinistra", "Left only", "Nur links", "Solo a la izquierda", "À gauche seulement", "Só à esquerda";
    StatoSoloDx: "Solo a destra", "Right only", "Nur rechts", "Solo a la derecha", "À droite seulement", "Só à direita";
    StatoTipo: "File e cartella", "File and folder", "Datei und Ordner", "Archivo y carpeta", "Fichier et dossier", "Ficheiro e pasta";
    StatoErrore: "Non si legge", "Unreadable", "Nicht lesbar", "No se puede leer", "Illisible", "Ilegível";
    RiassuntoCartelle: "{} diversi · {} solo a sinistra · {} solo a destra · {} uguali", "{} different · {} left only · {} right only · {} identical", "{} verschieden · {} nur links · {} nur rechts · {} gleich", "{} diferentes · {} solo a la izquierda · {} solo a la derecha · {} iguales", "{} différents · {} à gauche seulement · {} à droite seulement · {} identiques", "{} diferentes · {} só à esquerda · {} só à direita · {} iguais";
    NIgnorando: "{} uguali a parte quello che ignori", "{} same except for what you ignore", "{} gleich bis auf das Ignorierte", "{} iguales salvo lo que ignoras", "{} identiques sauf ce que vous ignorez", "{} iguais exceto o que ignora";
    NErrori: "{} illeggibili", "{} unreadable", "{} nicht lesbar", "{} ilegibles", "{} illisibles", "{} ilegíveis";
    NEsclusi: "{} esclusi", "{} excluded", "{} ausgeschlossen", "{} excluidos", "{} exclus", "{} excluídos";
    CartelleUguali: "Le due cartelle sono uguali", "The two folders are identical", "Die beiden Ordner sind gleich", "Las dos carpetas son iguales", "Les deux dossiers sont identiques", "As duas pastas são iguais";
    SovrascrivereTitolo: "Sovrascrivere {}?", "Overwrite {}?", "{} überschreiben?", "¿Sobrescribir {}?", "Écraser {} ?", "Substituir {}?";
    NFile: "{} file", "{} files", "{} Dateien", "{} archivos", "{} fichiers", "{} ficheiros";
    NelCestino: "La versione di adesso va nel Cestino.", "The current version goes to the Trash.", "Die jetzige Version kommt in den Papierkorb.", "La versión actual va a la Papelera.", "La version actuelle va à la corbeille.", "A versão atual vai para o Lixo.";
    SenzaCestino: "Qui il Cestino non si può usare: la versione di adesso andrà persa.", "The Trash cannot be used here: the current version will be lost.", "Der Papierkorb ist hier nicht verfügbar: Die jetzige Version geht verloren.", "Aquí no se puede usar la Papelera: la versión actual se perderá.", "La corbeille n’est pas utilisable ici : la version actuelle sera perdue.", "Aqui não se pode usar o Lixo: a versão atual perde-se.";
    NonCopiato: "Non copiato", "Not copied", "Nicht kopiert", "No copiado", "Non copié", "Não copiado";
    Impostazioni: "Impostazioni (Plancia)", "Settings (Plancia)", "Einstellungen (Plancia)", "Ajustes (Plancia)", "Réglages (Plancia)", "Definições (Plancia)";
    Chiudi: "Chiudi", "Close", "Schließen", "Cerrar", "Fermer", "Fechar";
}

pub fn t(testo: Testo) -> &'static str {
    let l = lingua();
    let i = rustbox::TUTTE.iter().position(|x| *x == l).unwrap_or(1);
    tabella(testo)[i]
}

/// Il testo con i `{}` riempiti in ordine.
pub fn con(testo: Testo, valori: &[&str]) -> String {
    let mut pezzi = t(testo).split("{}");
    let mut s = String::from(pezzi.next().unwrap_or_default());
    let mut valori = valori.iter();
    for p in pezzi {
        s.push_str(valori.next().copied().unwrap_or_default());
        s.push_str(p);
    }
    s
}

pub fn n_differenze(n: usize) -> String {
    if n == 1 { t(Testo::UnaDifferenza).into() } else { con(Testo::NDifferenze, &[&n.to_string()]) }
}

/// I tasti per passare da una differenza all'altra, da tenere in vista accanto al loro numero.
pub const TASTI: &str = "Alt+↓  Alt+↑";

/// Quale file si guarda tra quelli diversi delle due cartelle, da mettere in fondo alla riga.
pub fn posizione(serie: Option<&Serie>) -> String {
    match serie.map(Serie::posizione) {
        Some((i, n)) if n > 1 => {
            format!(" · {}", con(Testo::FileDiN, &[&i.to_string(), &n.to_string()]))
        }
        _ => String::new(),
    }
}

/// Quanti file per ogni stato, per la riga in fondo al confronto delle cartelle.
pub fn riassunto<'a>(stati: impl Iterator<Item = &'a Stato>, esclusi: usize) -> String {
    let (mut n, mut errori, mut ignorando) = ([0usize; 4], 0, 0);
    for s in stati {
        match s {
            Stato::Diverso | Stato::TipoDiverso => n[0] += 1,
            Stato::SoloSx => n[1] += 1,
            Stato::SoloDx => n[2] += 1,
            Stato::Uguale => n[3] += 1,
            Stato::UgualeIgnorando => ignorando += 1,
            Stato::Errore(_) => errori += 1,
        }
    }
    let mut s = String::new();
    if n[..3] == [0; 3] && errori == 0 {
        let come = if ignorando == 0 { Testo::CartelleUguali } else { Testo::UgualiIgnorando };
        s = format!("{} · ", t(come));
    }
    let n = n.map(|n| n.to_string());
    s += &con(Testo::RiassuntoCartelle, &n.each_ref().map(String::as_str));
    for (quanti, testo) in
        [(ignorando, Testo::NIgnorando), (errori, Testo::NErrori), (esclusi, Testo::NEsclusi)]
    {
        if quanti > 0 {
            s += &format!(" · {}", con(testo, &[&quanti.to_string()]));
        }
    }
    s
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn i_segnaposto_ci_sono_in_tutte_le_lingue() {
        for (testo, quanti) in [
            (Testo::NDifferenze, 1),
            (Testo::DiN, 2),
            (Testo::NonEsiste, 1),
            (Testo::NonScrivibile, 2),
            (Testo::CambiatoDettaglio, 1),
            (Testo::NVisti, 1),
            (Testo::NFile, 1),
            (Testo::RiassuntoCartelle, 4),
            (Testo::NErrori, 1),
            (Testo::OpzioneIgnota, 1),
            (Testo::FileDiN, 2),
            (Testo::NIgnorando, 1),
            (Testo::NEsclusi, 1),
            (Testo::SovrascrivereTitolo, 1),
        ] {
            for t in tabella(testo) {
                assert_eq!(t.matches("{}").count(), quanti, "{t}");
            }
        }
    }
}
