# Riscontro

Confronta due file di testo o due cartelle, mette le differenze una di fronte all'altra e le
copia da una parte all'altra. Un lavoro solo, alla maniera di WinMerge.

Fa parte di **Rustbox**, una raccolta di programmini in Rust: la lingua si sceglie nella
[Plancia](https://github.com/andreae75/plancia), altrimenti è quella del sistema.

## Che cosa fa

- **File**: due colonne che scorrono insieme, con le righe allineate e le parole diverse
  evidenziate. Si scrive da tutte e due le parti. A sinistra, una mappa di tutto il file.
  (Su Windows si scrive una riga alla volta.)
- **Colori del codice** per i linguaggi più comuni (Rust, Python, JavaScript e TypeScript, C, C++, C#,
  Java, Go, PHP, HTML, CSS, SQL, JSON, YAML, shell, PowerShell, Visual Basic e molti altri),
  riconosciuti dal nome del file. Cambia solo il colore delle lettere: lo sfondo resta alle
  differenze. Si spengono in Plancia, anche a Riscontro aperto.
- **Cartelle**: l'elenco dei file diversi o presenti da una parte sola, sottocartelle comprese,
  confrontando il contenuto. Doppio clic apre i due file; se da una parte manca, si parte da un
  file vuoto, che nasce quando si salva. Dopo l'ultima differenza di un file, Alt+↓ passa al
  prossimo file diverso (e Alt+↑, dalla prima, a quello prima); se c'è da salvare lo chiede.
- **Codifica e a capo restano quelli di ogni file** (UTF-8 con o senza BOM, UTF-16 con BOM,
  Windows-1252; LF, CRLF, CR, anche mescolati): le righe non toccate tornano identiche, byte per
  byte. Le righe copiate prendono gli a capo del file di arrivo.
- Si possono ignorare gli spazi (tab compresi) e le maiuscole, e tra cartelle anche gli a capo: un
  file di testo diverso solo in quello conta come uguale, e si vede con «Mostra anche i file
  uguali». Tra due file gli a capo diversi non sono mai differenze: lo dice la riga in fondo.
- `riscontro A B` confronta subito, e va bene anche per `git difftool`:

  ```sh
  git config --global diff.tool riscontro
  git config --global difftool.riscontro.cmd 'riscontro "$LOCAL" "$REMOTE"'
  ```

- **Dal terminale, da uno script o da un'AI**: `riscontro --diff A B` scrive le differenze come testo,
  senza finestra e senza toccare niente.

## Dal terminale

```sh
riscontro --diff vecchio.rs nuovo.rs
riscontro --diff --ignore-eol cartella1 cartella2
riscontro --help
```

- Due file: il formato unificato di `diff -u`. Se cambiano anche la codifica o gli a capo lo dice
  una prima riga che comincia con `#`.
- Due cartelle: una riga per file, `different`, `only-left`, `only-right`, `type-differs` o `error`,
  poi un tab e il percorso; in fondo il conto.
- Esce con 0 se sono uguali, 1 se sono diversi, 2 se c'è un errore.
- `--ignore-eol`, `--ignore-space` e `--ignore-case` ignorano a capo, spazi e maiuscole. Le scelte
  fatte nella finestra qui non contano; i nomi esclusi delle cartelle sì.

Su Windows serve anche `Riscontro.com` (vedi Installazione): la shell non aspetta i programmi con la
finestra, e senza il testo può andare perso.

## Per non perdere niente

- Un file si scrive prima con un nome provvisorio e poi prende il posto di quello vecchio.
- Se un altro programma ha cambiato il file nel frattempo, Riscontro lo dice prima di salvare.
- Se la codifica del file non ha un carattere, non salva e dice quale.
- Tra cartelle, prima di sovrascrivere chiede, e la versione vecchia va nel Cestino. Dove il
  Cestino non c'è (certi dischi di rete) lo dice e chiede di nuovo.
- Non cancella mai: un file che c'è da una parte sola si può solo copiare dall'altra.

## Comandi

| Cosa | Come |
|---|---|
| Differenza seguente, precedente (tra cartelle: il file) | Alt+↓, Alt+↑ (o F8, Maiusc+F8) |
| Copiare a destra, a sinistra | Alt+→, Alt+←, o le frecce tra le due colonne |
| Annulla, ripeti | Ctrl+Z, Ctrl+Y |
| Salvare le parti cambiate | Ctrl+S |
| Ricaricare | F5 |
| Nuovo confronto | Ctrl+N |
| Chiudere | Ctrl+W o Ctrl+Q |

Su Windows, nel confronto di due file, le frecce spostano il cursore tra righe e colonne, e in più:

| Cosa | Come |
|---|---|
| Scrivere nella riga | Invio, F2, o un clic sulla riga già scelta |
| Finire, rinunciare | Invio, Esc |
| Aggiungere una riga sotto, togliere la riga | Ins, Canc |
| Andare di lato nelle righe lunghe | Maiusc+rotella |

Le scelte stanno in `~/.config/riscontro/impostazioni.ini` (Windows:
`%APPDATA%\riscontro\impostazioni.ini`). Lì si cambiano anche i nomi che nel
confronto delle cartelle si saltano: di partenza `escludi=.git;.svn;.hg`, e `*` vale per
qualunque cosa (`*.tmp`). Quanti ne ha saltati è scritto in fondo all'elenco.

## Cosa non fa

- Non confronta tre file, immagini, Word, Excel o PDF. Dei file che non sono testo, o più grandi di
  64 MB, dice solo se sono uguali.
- Non colora il codice nei file con più di 50.000 righe, né le righe oltre 2.000 caratteri.
- Non segue i collegamenti simbolici: confronta dove puntano.
- Se due righe diverse hanno altezze diverse (per esempio per un'emoji da una parte sola),
  l'allineamento sotto può sballare di qualche pixel.
- Su Windows il carattere è Consolas in tutta la finestra, e non si può cambiare.

## Installazione

**Windows** (WinUI 3): `cargo build --release -p riscontro-winui`, che usa il Windows App Runtime 2
già installato. In `target\release` nascono due programmi, da mettere nella stessa cartella:

- `Riscontro.exe`, la finestra;
- `riscontro-terminale.exe`, da copiare con il nome `Riscontro.com`: scrivendo `riscontro` in un
  terminale Windows sceglie quello.

**Linux** (GTK4): `./installa.sh` lo installa per l'utente in `~/.local`, senza sudo.

## Provato

**La finestra per Windows è una bozza**: passa il controllo di compilazione, ma non è ancora stata
usata su un PC Windows. Meglio provarla su copie dei file.

Quella per Linux su Ubuntu 26.04, in una sessione grafica di prova. Le prove automatiche (`cargo test`)
controllano codifiche e a capo, le copie, annulla e ripeti (anche con centinaia di modifiche a
caso), il salvataggio, i collegamenti, le cartelle e le esclusioni. Due file da 200.000 righe con
2.000 differenze si aprono e si possono usare subito, ma GTK finisce di misurarli in una dozzina
di secondi. Non sono stati provati: dischi di rete, testo ingrandito, lettore di schermo.

Le definizioni dei linguaggi sono quelle raccolte da [bat](https://github.com/sharkdp/bat) e
[two-face](https://codeberg.org/CosmicHarper/two-face), lette con
[syntect](https://github.com/trishume/syntect); quelle di PowerShell e Visual Basic, più
semplici, sono scritte per Riscontro.

Il codice è scritto con l'aiuto dell'IA (Claude). Licenza MIT.
