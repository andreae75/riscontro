//! Il confronto di due cartelle: l'elenco dei file diversi, che si aprono con Invio e si
//! copiano da una parte all'altra.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use gtk::prelude::*;
use gtk::{gio, glib};
use riscontro_nucleo::cartelle::{Avanzamento, Ignora, Stato, Voce, confronta, riguarda};
use riscontro_nucleo::lingua::{TASTI, con, riassunto};
use riscontro_nucleo::{Lato, Serie, Testo, impostazioni, scrivi, t};

use crate::finestra::{abilita, chiedi, errore, nuova};

/// I file aperti da qui in altre finestre, da riguardare al ritorno. Lo riempiono anche loro.
pub type Aperti = Rc<RefCell<BTreeSet<PathBuf>>>;

pub struct Pagina {
    pub radice: gtk::Stack,
    finestra: gtk::ApplicationWindow,
    cartelle: [PathBuf; 2],
    voci: gio::ListStore,
    tabella: gtk::ColumnView,
    filtro: gtk::CustomFilter,
    scelte: gtk::MultiSelection,
    stato: gtk::Label,
    conto: gtk::Label,
    mostra_uguali: Rc<Cell<bool>>,
    ignora: Cell<Ignora>,
    esclusi: Cell<usize>,
    lavoro: RefCell<Option<Arc<Avanzamento>>>,
    /// I file aperti in un'altra finestra: tornando qui si riguardano.
    aperti: Aperti,
}

fn voce(o: &glib::Object) -> std::cell::Ref<'_, Voce> {
    o.downcast_ref::<glib::BoxedAnyObject>().expect("l'elenco contiene solo voci").borrow()
}

fn nome_stato(s: &Stato) -> &'static str {
    t(match s {
        Stato::Uguale => Testo::StatoUguale,
        Stato::UgualeIgnorando => Testo::StatoIgnorando,
        Stato::Diverso => Testo::StatoDiverso,
        Stato::SoloSx => Testo::StatoSoloSx,
        Stato::SoloDx => Testo::StatoSoloDx,
        Stato::TipoDiverso => Testo::StatoTipo,
        Stato::Errore(_) => Testo::StatoErrore,
    })
}

fn dettagli(v: &Voce, lato: Lato) -> String {
    let data = v.date[lato.i()]
        .and_then(|d| d.duration_since(SystemTime::UNIX_EPOCH).ok())
        .and_then(|d| glib::DateTime::from_unix_local(d.as_secs() as i64).ok())
        .and_then(|d| d.format("%x %H:%M").ok());
    let misura = v.misure[lato.i()].map(glib::format_size);
    [misura, data].into_iter().flatten().map(String::from).collect::<Vec<_>>().join(" · ")
}

fn colonna(titolo: &str, testo: fn(&Voce) -> String) -> gtk::ColumnViewColumn {
    let f = gtk::SignalListItemFactory::new();
    f.connect_setup(|_, x| {
        let l = gtk::Label::new(None);
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        if let Some(x) = x.downcast_ref::<gtk::ListItem>() {
            x.set_child(Some(&l));
        }
    });
    f.connect_bind(move |_, x| {
        let Some(x) = x.downcast_ref::<gtk::ListItem>() else { return };
        if let (Some(o), Some(l)) = (x.item(), x.child().and_downcast::<gtk::Label>()) {
            let v = voce(&o);
            l.set_text(&testo(&v));
            l.set_tooltip_text(match &v.stato {
                Stato::Errore(e) => Some(e),
                _ => None,
            });
            if v.stato.uguale() {
                l.add_css_class("dim-label");
            } else {
                l.remove_css_class("dim-label");
            }
        }
    });
    let c = gtk::ColumnViewColumn::new(Some(titolo), Some(f));
    c.set_resizable(true);
    c.set_sorter(Some(&gtk::CustomSorter::new(move |a, b| {
        testo(&voce(a)).to_lowercase().cmp(&testo(&voce(b)).to_lowercase()).into()
    })));
    c
}

impl Pagina {
    pub fn nuova(finestra: &gtk::ApplicationWindow, sx: PathBuf, dx: PathBuf) -> Rc<Self> {
        let mostra_uguali = Rc::new(Cell::new(impostazioni::mostra_uguali()));
        let voci = gio::ListStore::new::<glib::BoxedAnyObject>();
        let mostra = mostra_uguali.clone();
        let filtro = gtk::CustomFilter::new(move |o| mostra.get() || !voce(o).stato.uguale());
        let filtrate = gtk::FilterListModel::new(Some(voci.clone()), Some(filtro.clone()));
        let tabella = gtk::ColumnView::new(None::<gtk::SelectionModel>);
        let ordinate = gtk::SortListModel::new(Some(filtrate), tabella.sorter());
        let scelte = gtk::MultiSelection::new(Some(ordinate));
        tabella.set_model(Some(&scelte));
        tabella.set_show_row_separators(true);
        tabella.add_css_class("data-table");
        let nome = colonna(t(Testo::Nome), |v| {
            let barra = if v.cartella { "/" } else { "" };
            format!("{}{barra}", v.percorso.display())
        });
        nome.set_expand(true);
        tabella.append_column(&nome);
        tabella.append_column(&colonna(t(Testo::Stato), |v| nome_stato(&v.stato).into()));
        for (titolo, testo) in [
            (Testo::Sinistra, (|v| dettagli(v, Lato::Sx)) as fn(&Voce) -> String),
            (Testo::Destra, |v| dettagli(v, Lato::Dx)),
        ] {
            let c = colonna(t(titolo), testo);
            // «12 kB · data» non si mette in ordine in modo sensato.
            c.set_sorter(None::<&gtk::Sorter>);
            tabella.append_column(&c);
        }

        let testa = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        testa.set_homogeneous(true);
        testa.add_css_class("riscontro-testa");
        for p in [&sx, &dx] {
            let l = gtk::Label::new(Some(&p.to_string_lossy()));
            l.set_xalign(0.0);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Start);
            l.set_tooltip_text(Some(&p.to_string_lossy()));
            testa.append(&l);
        }
        let scorre = gtk::ScrolledWindow::new();
        scorre.set_child(Some(&tabella));
        scorre.set_vexpand(true);
        let stato = gtk::Label::new(None);
        stato.set_xalign(0.0);
        stato.add_css_class("riscontro-stato");
        stato.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let elenco = gtk::Box::new(gtk::Orientation::Vertical, 0);
        elenco.append(&testa);
        elenco.append(&scorre);
        elenco.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        elenco.append(&stato);

        let attesa = gtk::Box::new(gtk::Orientation::Vertical, 12);
        attesa.set_valign(gtk::Align::Center);
        attesa.set_halign(gtk::Align::Center);
        let gira = gtk::Spinner::new();
        gira.set_size_request(32, 32);
        gira.start();
        let conto = gtk::Label::new(None);
        conto.add_css_class("dim-label");
        attesa.append(&gira);
        attesa.append(&gtk::Label::new(Some(t(Testo::Confronto))));
        attesa.append(&conto);

        let radice = gtk::Stack::new();
        radice.add_named(&attesa, Some("attesa"));
        radice.add_named(&elenco, Some("elenco"));

        let p = Rc::new(Pagina {
            radice,
            finestra: finestra.clone(),
            cartelle: [sx, dx],
            voci,
            tabella: tabella.clone(),
            filtro,
            scelte,
            stato,
            conto,
            mostra_uguali,
            ignora: Cell::new(impostazioni::ignora()),
            esclusi: Cell::new(0),
            lavoro: RefCell::new(None),
            aperti: Aperti::default(),
        });
        let debole = Rc::downgrade(&p);
        tabella.connect_activate(move |_, i| {
            if let Some(p) = debole.upgrade() {
                p.apri(i);
            }
        });
        let debole = Rc::downgrade(&p);
        p.scelte.connect_selection_changed(move |_, _, _| {
            if let Some(p) = debole.upgrade() {
                p.abilita_copie();
            }
        });
        let debole = Rc::downgrade(&p);
        finestra.connect_is_active_notify(move |f| {
            if let Some(p) = debole.upgrade()
                && f.is_active()
            {
                p.riguarda_aperti();
            }
        });
        let nome = |p: &PathBuf| p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned();
        let (a, b) = (nome(&p.cartelle[0]), nome(&p.cartelle[1]));
        finestra.set_title(Some(&if a == b { a } else { format!("{a} ↔ {b}") }));
        p.ricarica();
        p
    }

    pub fn ferma(&self) {
        if let Some(l) = self.lavoro.borrow().as_ref() {
            l.ferma.store(true, Ordering::Relaxed);
        }
    }

    pub fn ricarica(self: &Rc<Self>) {
        self.ferma();
        let lavoro = Arc::new(Avanzamento::default());
        *self.lavoro.borrow_mut() = Some(lavoro.clone());
        self.radice.set_visible_child_name("attesa");
        self.conto.set_text("");
        self.voci.remove_all();
        self.abilita_copie();
        let debole = Rc::downgrade(self);
        let guarda = Arc::downgrade(&lavoro);
        glib::timeout_add_local(Duration::from_millis(150), move || {
            let (Some(p), Some(l)) = (debole.upgrade(), guarda.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            p.conto.set_text(&con(Testo::NVisti, &[&l.visti.load(Ordering::Relaxed).to_string()]));
            glib::ControlFlow::Continue
        });
        let p = self.clone();
        glib::spawn_future_local(async move {
            let [sx, dx] = p.cartelle.clone();
            let l = lavoro.clone();
            let via = impostazioni::esclusioni();
            let ignora = p.ignora.get();
            let esito = gio::spawn_blocking(move || confronta(&sx, &dx, &via, ignora, &l)).await;
            // Fermato, o ripartito da capo: questo risultato non serve più.
            if lavoro.ferma.load(Ordering::Relaxed) {
                return;
            }
            *p.lavoro.borrow_mut() = None;
            match esito {
                Ok(Ok(elenco)) => {
                    p.esclusi.set(elenco.esclusi);
                    let voci: Vec<_> = elenco.voci.into_iter().map(glib::BoxedAnyObject::new).collect();
                    p.voci.extend_from_slice(&voci);
                }
                Ok(Err(e)) => errore(&p.finestra, t(Testo::NonSiApre), &e.to_string()),
                Err(_) => errore(&p.finestra, t(Testo::NonSiApre), ""),
            }
            p.radice.set_visible_child_name("elenco");
            p.riassumi();
        });
    }

    /// Che cosa non conta: i file vanno riletti.
    pub fn ignora(self: &Rc<Self>, ignora: Ignora) {
        if self.ignora.replace(ignora) != ignora {
            self.ricarica();
        }
    }

    pub fn mostra_uguali(&self, si: bool) {
        self.mostra_uguali.set(si);
        self.filtro.changed(gtk::FilterChange::Different);
    }

    fn riassumi(&self) {
        let voci: Vec<_> = self.voci.iter::<glib::Object>().flatten().map(|o| voce(&o).stato.clone()).collect();
        let ce_ne = voci.iter().any(|s| !s.uguale());
        let tasti = if ce_ne { format!(" · {TASTI}") } else { String::new() };
        self.stato.set_text(&(riassunto(voci.iter(), self.esclusi.get()) + &tasti));
        abilita(&self.finestra, "precedente", ce_ne);
        abilita(&self.finestra, "successiva", ce_ne);
    }

    /// Sceglie la prossima voce diversa, o quella prima, nell'ordine in cui si vedono.
    pub fn muovi(&self, avanti: bool) {
        let scelte = self.scelte.selection();
        let diversa = |i: &u32| self.scelte.item(*i).is_some_and(|o| !voce(&o).stato.uguale());
        let quante = self.scelte.n_items();
        let quale = if avanti {
            let da = if scelte.is_empty() { 0 } else { scelte.maximum() + 1 };
            (da..quante).find(diversa)
        } else {
            let fino = if scelte.is_empty() { quante } else { scelte.minimum() };
            (0..fino).rev().find(diversa)
        };
        if let Some(i) = quale {
            let come = gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT;
            self.tabella.scroll_to(i, None, come, None);
        }
    }

    fn scelte(&self) -> Vec<Voce> {
        let quali = self.scelte.selection();
        (0..quali.size() as u32)
            .filter_map(|i| self.scelte.item(quali.nth(i)))
            .map(|o| voce(&o).clone())
            .collect()
    }

    /// Le voci scelte che da una parte ci sono e dall'altra no, o sono diverse.
    fn da_copiare(&self, da: Lato) -> Vec<Voce> {
        let solo_mia = if da == Lato::Sx { Stato::SoloSx } else { Stato::SoloDx };
        let mut v = self.scelte();
        v.retain(|v| v.stato == Stato::Diverso || v.stato == solo_mia);
        v
    }

    fn abilita_copie(&self) {
        abilita(&self.finestra, "copia-dx", !self.da_copiare(Lato::Sx).is_empty());
        abilita(&self.finestra, "copia-sx", !self.da_copiare(Lato::Dx).is_empty());
    }

    /// Apre i due file in un'altra finestra. Se da una parte manca, si parte da un file vuoto.
    fn apri(&self, i: u32) {
        let Some(o) = self.scelte.item(i) else { return };
        let v = voce(&o).clone();
        let Some(app) = self.finestra.application() else { return };
        if v.cartella {
            return;
        }
        // Da lì si passa agli altri file diversi, nell'ordine in cui si vedono qui.
        let voci = (0..self.scelte.n_items())
            .filter_map(|i| self.scelte.item(i))
            .map(|o| voce(&o).clone())
            .filter(|x| !x.cartella && (!x.stato.uguale() || x.percorso == v.percorso))
            .map(|x| x.percorso)
            .collect();
        if let Some(serie) = Serie::nuova(self.cartelle.clone(), voci, &v.percorso) {
            self.aperti.borrow_mut().insert(v.percorso);
            nuova(&app).apri_serie(serie, self.aperti.clone());
        }
    }

    fn riguarda_aperti(&self) {
        // Le altre finestre possono essere ancora aperte: si riguardano a ogni ritorno.
        let aperti = self.aperti.borrow().clone();
        for p in &aperti {
            self.riguarda(p, false);
        }
        self.riassumi_se_pronto();
    }

    fn riassumi_se_pronto(&self) {
        if self.lavoro.borrow().is_none() {
            self.riassumi();
            self.abilita_copie();
        }
    }

    /// Rifà una riga dell'elenco. Una cartella appena copiata tutta intera è uguale.
    fn riguarda(&self, percorso: &PathBuf, copiata: bool) {
        let dove = self.voci.iter::<glib::Object>().flatten().position(|o| voce(&o).percorso == *percorso);
        let Some(i) = dove.map(|i| i as u32) else { return };
        let [sx, dx] = &self.cartelle;
        match riguarda(sx, dx, percorso, self.ignora.get()) {
            Some(mut v) => {
                if copiata && v.cartella {
                    v.stato = Stato::Uguale;
                }
                // Se non è cambiata resta com'è, anche scelta.
                let prima = self.voci.item(i).map(|o| voce(&o).clone());
                if prima.is_some_and(|p| (p.stato, p.misure, p.date) == (v.stato.clone(), v.misure, v.date)) {
                    return;
                }
                self.voci.splice(i, 1, &[glib::BoxedAnyObject::new(v)]);
            }
            None => self.voci.remove(i),
        }
    }

    /// Copia le voci scelte da una parte all'altra. Prima di sovrascrivere chiede, e la
    /// versione vecchia va nel Cestino.
    pub async fn copia(self: Rc<Self>, da: Lato) {
        let voci = self.da_copiare(da);
        let sopra: Vec<_> = voci.iter().filter(|v| v.stato == Stato::Diverso).collect();
        let titolo = |quanti: usize, primo: Option<String>| {
            let cosa = match (quanti, primo) {
                (1, Some(p)) => p,
                (n, _) => con(Testo::NFile, &[&n.to_string()]),
            };
            con(Testo::SovrascrivereTitolo, &[&cosa])
        };
        let bottoni = [Testo::NonFarlo, Testo::Sovrascrivi];
        if !sopra.is_empty() {
            let titolo = titolo(sopra.len(), Some(sopra[0].percorso.display().to_string()));
            if chiedi(&self.finestra, &titolo, t(Testo::NelCestino), &bottoni).await != 1 {
                return;
            }
        }
        let mia = self.cartelle[da.i()].clone();
        let sua = self.cartelle[da.altro().i()].clone();
        let mut lavori: Vec<_> = voci.iter().map(|v| (v.percorso.clone(), v.stato == Stato::Diverso)).collect();
        let mut cestino = true;
        let mut errori = Vec::new();
        loop {
            let (mia, sua) = (mia.clone(), sua.clone());
            let esito = gio::spawn_blocking(move || {
                let (mut fatti, mut senza, mut errori) = (Vec::new(), Vec::new(), Vec::new());
                for (p, c_e) in lavori {
                    let arrivo = sua.join(&p);
                    if c_e
                        && cestino
                        && gio::File::for_path(&arrivo).trash(gio::Cancellable::NONE).is_err()
                    {
                        senza.push((p, true));
                        continue;
                    }
                    match scrivi::copia(&mia.join(&p), &arrivo) {
                        Ok(()) => fatti.push(p),
                        Err(e) => errori.push((p, e.to_string())),
                    }
                }
                (fatti, senza, errori)
            })
            .await;
            let Ok((fatti, senza, sbagliati)) = esito else { return };
            for p in &fatti {
                self.riguarda(p, true);
            }
            for (p, e) in sbagliati {
                self.riguarda(&p, false);
                errori.push(format!("{}: {e}", p.display()));
            }
            if senza.is_empty() {
                break;
            }
            // Per esempio su un disco di rete: si chiede di nuovo, dicendo che non si torna indietro.
            let titolo = titolo(senza.len(), Some(senza[0].0.display().to_string()));
            if chiedi(&self.finestra, &titolo, t(Testo::SenzaCestino), &bottoni).await != 1 {
                break;
            }
            lavori = senza;
            cestino = false;
        }
        self.riassumi_se_pronto();
        if !errori.is_empty() {
            let resto = errori.len().saturating_sub(10);
            errori.truncate(10);
            if resto > 0 {
                errori.push(format!("… +{resto}"));
            }
            errore(&self.finestra, t(Testo::NonCopiato), &errori.join("\n"));
        }
    }
}
