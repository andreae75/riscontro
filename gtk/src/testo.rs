//! Il confronto di due file di testo: si scrive da tutte e due le parti, e con le frecce si
//! copia una differenza dall'una all'altra.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::glib;
use riscontro_nucleo::lingua::{TASTI, con, n_differenze};
use riscontro_nucleo::sintassi::{Colori, Pittore, Tratti};
use riscontro_nucleo::{
    Cambio, Confronto, Documento, ErroreSalva, Esito, Fine, Lato, Opzioni, Testo, impostazioni, parole, t,
};

use crate::finestra::{chiedi, errore};
use crate::lavagna::{Fascia, Lavagna};

const FRECCE: i32 = 56;
const MAPPA: i32 = 16;
/// Si ricalcola quando chi scrive si ferma un attimo.
const PAUSA: Duration = Duration::from_millis(120);

pub struct Pagina {
    pub radice: gtk::Box,
    finestra: gtk::ApplicationWindow,
    c: RefCell<Confronto>,
    viste: [Lavagna; 2],
    scorrono: [gtk::ScrolledWindow; 2],
    nomi: [gtk::Label; 2],
    formati: [gtk::Label; 2],
    stato: gtk::Label,
    frecce: gtk::DrawingArea,
    mappa: gtk::DrawingArea,
    numeri: [gtk::DrawingArea; 2],
    corrente: Cell<Option<usize>>,
    /// La riga di sinistra da cui cercare la differenza seguente, se nessuna è scelta.
    /// La posizione tra i file diversi di due cartelle, se viene da lì.
    serie: RefCell<Option<String>>,
    segno: Cell<usize>,
    /// Il testo lo stiamo cambiando noi, non chi scrive.
    interno: Cell<bool>,
    da_leggere: [Cell<bool>; 2],
    in_attesa: Cell<bool>,
    scorro: Cell<bool>,
    /// C'è già un ridisegno in arrivo.
    ridisegno: Cell<bool>,
    // I colori del codice.
    colora: Cell<bool>,
    pittore: Pittore,
    colori: mpsc::Receiver<Colori>,
    /// La versione chiesta di ogni lato, e i colori arrivati con la versione a cui si riferiscono.
    chiesti: [Cell<u64>; 2],
    tratti: [RefCell<(u64, Vec<Tratti>)>; 2],
    /// Le righe già colorate.
    colorate: [RefCell<Range<usize>>; 2],
    finiti: [Cell<u64>; 2],
    aspetto_colori: Cell<bool>,
    coloro: Cell<bool>,
}

fn disegno(larga: i32) -> gtk::DrawingArea {
    let d = gtk::DrawingArea::new();
    d.set_content_width(larga);
    d.set_vexpand(true);
    d
}

impl Pagina {
    pub fn nuova(finestra: &gtk::ApplicationWindow, sx: Documento, dx: Documento, o: Opzioni) -> Rc<Self> {
        let viste = [Lavagna::nuova(), Lavagna::nuova()];
        let griglia = gtk::Grid::new();
        griglia.set_vexpand(true);
        let etichetta = || {
            let l = gtk::Label::new(None);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Start);
            l.set_xalign(0.0);
            l.set_hexpand(true);
            l
        };
        let nomi = [etichetta(), etichetta()];
        let formati = [gtk::Label::new(None), gtk::Label::new(None)];
        let numeri = [disegno(30), disegno(30)];
        let scorrono = [0, 1].map(|i| {
            let s = gtk::ScrolledWindow::new();
            s.set_child(Some(&viste[i]));
            // Una barra sola, a destra: le due parti scorrono insieme.
            if i == 0 {
                s.set_vscrollbar_policy(gtk::PolicyType::External);
            }
            s
        });
        let mappa = disegno(MAPPA);
        let frecce = disegno(FRECCE);
        griglia.attach(&mappa, 0, 1, 1, 1);
        griglia.attach(&frecce, 3, 1, 1, 1);
        for i in 0..2 {
            let testa = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            testa.add_css_class("riscontro-testa");
            formati[i].add_css_class("dim-label");
            testa.append(&nomi[i]);
            testa.append(&formati[i]);
            let colonna = 1 + 3 * i as i32;
            griglia.attach(&testa, colonna, 0, 2, 1);
            griglia.attach(&numeri[i], colonna, 1, 1, 1);
            griglia.attach(&scorrono[i], colonna + 1, 1, 1, 1);
            viste[i].update_property(&[gtk::accessible::Property::Label(t(if i == 0 {
                Testo::Sinistra
            } else {
                Testo::Destra
            }))]);
        }
        // Le due parti sempre larghe uguali.
        let misura = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        misura.add_widget(&scorrono[0]);
        misura.add_widget(&scorrono[1]);

        let stato = gtk::Label::new(None);
        stato.set_xalign(0.0);
        stato.add_css_class("riscontro-stato");
        let radice = gtk::Box::new(gtk::Orientation::Vertical, 0);
        radice.append(&griglia);
        radice.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        radice.append(&stato);

        let (pittore, colori) = Pittore::nuovo();
        let p = Rc::new(Pagina {
            radice,
            finestra: finestra.clone(),
            c: RefCell::new(Confronto::nuovo(sx, dx, o)),
            viste,
            scorrono,
            nomi,
            formati,
            stato,
            frecce,
            mappa,
            numeri,
            corrente: Cell::new(None),
            serie: RefCell::new(None),
            segno: Cell::new(0),
            interno: Cell::new(false),
            da_leggere: Default::default(),
            in_attesa: Cell::new(false),
            scorro: Cell::new(false),
            ridisegno: Cell::new(false),
            colora: Cell::new(impostazioni::colora_codice()),
            pittore,
            colori,
            chiesti: Default::default(),
            tratti: Default::default(),
            colorate: [RefCell::new(0..0), RefCell::new(0..0)],
            finiti: Default::default(),
            aspetto_colori: Cell::new(false),
            coloro: Cell::new(false),
        });
        p.collega();
        p.riempi();
        p.viste[1].grab_focus();
        p.muovi(true);
        p
    }

    fn collega(self: &Rc<Self>) {
        for lato in Lato::TUTTI {
            let i = lato.i();
            let buffer = self.viste[i].buffer();
            let debole = Rc::downgrade(self);
            buffer.connect_changed(move |_| {
                if let Some(p) = debole.upgrade()
                    && !p.interno.get()
                {
                    p.da_leggere[i].set(true);
                    p.leggi_tra_poco();
                }
            });
            // Cliccando in una differenza la si sceglie.
            let debole = Rc::downgrade(self);
            buffer.connect_cursor_position_notify(move |b| {
                let Some(p) = debole.upgrade() else { return };
                if p.interno.get() || p.da_leggere[i].get() {
                    return;
                }
                let riga = b.iter_at_mark(&b.get_insert()).line() as usize;
                let qui = p.c.borrow().blocchi().iter().position(|b| b.righe[i].contains(&riga));
                p.scegli(qui);
                if qui.is_none() && lato == Lato::Sx {
                    p.segno.set(riga);
                }
            });
            // Le due parti scorrono insieme, in alto e in basso e di lato.
            for (mia, sua) in [
                (self.scorrono[i].vadjustment(), self.scorrono[1 - i].vadjustment()),
                (self.scorrono[i].hadjustment(), self.scorrono[1 - i].hadjustment()),
            ] {
                let debole = Rc::downgrade(self);
                mia.connect_value_changed(move |a| {
                    let Some(p) = debole.upgrade() else { return };
                    if !p.scorro.replace(true) {
                        sua.set_value(a.value());
                        p.scorro.set(false);
                    }
                    p.ridisegna();
                });
            }
            let debole = Rc::downgrade(self);
            self.scorrono[i].vadjustment().connect_changed(move |_| {
                // Aprendo un file grande arriva centinaia di volte: basta ridisegnare ogni tanto.
                if let Some(p) = debole.upgrade()
                    && !p.ridisegno.replace(true)
                {
                    glib::timeout_add_local_once(PAUSA, move || {
                        p.ridisegno.set(false);
                        p.ridisegna();
                    });
                }
            });
            let debole = Rc::downgrade(self);
            self.numeri[i].set_draw_func(move |d, cr, larga, _| {
                if let Some(p) = debole.upgrade() {
                    p.disegna_numeri(lato, d, cr, larga);
                }
            });
        }

        let debole = Rc::downgrade(self);
        self.frecce.set_draw_func(move |d, cr, larga, alta| {
            if let Some(p) = debole.upgrade() {
                p.disegna_frecce(d, cr, larga, alta);
            }
        });
        let clic = gtk::GestureClick::new();
        let debole = Rc::downgrade(self);
        clic.connect_released(move |_, _, x, y| {
            let Some(p) = debole.upgrade() else { return };
            if let Some(i) = p.freccia_in(y) {
                p.copia_questa(i, if x < FRECCE as f64 / 2.0 { Lato::Dx } else { Lato::Sx });
            }
        });
        self.frecce.add_controller(clic);
        let sopra = gtk::EventControllerMotion::new();
        let debole = Rc::downgrade(self);
        sopra.connect_motion(move |_, x, y| {
            let Some(p) = debole.upgrade() else { return };
            let c_e = p.freccia_in(y).is_some();
            p.frecce.set_cursor_from_name(c_e.then_some("pointer"));
            let aiuto = if x < FRECCE as f64 / 2.0 { Testo::CopiaSx } else { Testo::CopiaDx };
            p.frecce.set_tooltip_text(c_e.then(|| t(aiuto)));
        });
        self.frecce.add_controller(sopra);
        // La rotella funziona anche qui in mezzo.
        let rotella = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let debole = Rc::downgrade(self);
        rotella.connect_scroll(move |_, _, dy| {
            if let Some(p) = debole.upgrade() {
                let v = p.scorrono[1].vadjustment();
                v.set_value(v.value() + dy * 3.0 * p.viste[1].alta() as f64);
            }
            glib::Propagation::Stop
        });
        self.frecce.add_controller(rotella);

        let debole = Rc::downgrade(self);
        self.mappa.set_draw_func(move |_, cr, larga, alta| {
            if let Some(p) = debole.upgrade() {
                p.disegna_mappa(cr, larga, alta);
            }
        });
        let trascina = gtk::GestureDrag::new();
        let vai = |p: &Pagina, y: f64| {
            let v = p.scorrono[1].vadjustment();
            let frazione = y / p.mappa.height().max(1) as f64;
            v.set_value(frazione * v.upper() - v.page_size() / 2.0);
        };
        let debole = Rc::downgrade(self);
        trascina.connect_drag_begin(move |_, _, y| {
            if let Some(p) = debole.upgrade() {
                vai(&p, y);
            }
        });
        let debole = Rc::downgrade(self);
        trascina.connect_drag_update(move |g, _, dy| {
            if let (Some(p), Some((_, y))) = (debole.upgrade(), g.start_point()) {
                vai(&p, y + dy);
            }
        });
        self.mappa.add_controller(trascina);
    }

    fn ridisegna(self: &Rc<Self>) {
        self.colora_tra_poco();
        self.frecce.queue_draw();
        self.mappa.queue_draw();
        for n in &self.numeri {
            n.queue_draw();
        }
    }

    /// Il testo appena cambiato GTK lo misura con calma: solo dopo si sa dove stanno le righe.
    fn ridisegna_dopo(&self) {
        let mut tutti = vec![self.frecce.downgrade()];
        tutti.extend(self.numeri.iter().map(|n| n.downgrade()));
        glib::idle_add_local_full(glib::Priority::LOW, move || {
            for d in tutti.iter().filter_map(|d| d.upgrade()) {
                d.queue_draw();
            }
            glib::ControlFlow::Break
        });
    }

    /// Chiede i colori del testo di adesso; arrivano un po' alla volta da un altro thread.
    fn chiedi_colori(self: &Rc<Self>) {
        if !self.colora.get() {
            return;
        }
        for lato in Lato::TUTTI {
            let i = lato.i();
            let versione = self.chiesti[i].get() + 1;
            self.chiesti[i].set(versione);
            let c = self.c.borrow();
            let d = c.documento(lato);
            let righe = d.righe.iter().map(|r| r.testo.clone()).collect();
            self.pittore.colora(lato, versione, &d.percorso, righe);
        }
        if self.aspetto_colori.replace(true) {
            return;
        }
        let debole = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(25), move || {
            let Some(p) = debole.upgrade() else { return glib::ControlFlow::Break };
            p.prendi_colori();
            if p.aspetto_colori.get() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }

    fn prendi_colori(self: &Rc<Self>) {
        for c in self.colori.try_iter() {
            let i = c.lato.i();
            if c.versione == self.chiesti[i].get() {
                *self.tratti[i].borrow_mut() = (c.versione, c.righe);
                *self.colorate[i].borrow_mut() = 0..0;
                if c.finito {
                    self.finiti[i].set(c.versione);
                }
            }
        }
        let finiti = (0..2).all(|i| self.finiti[i].get() == self.chiesti[i].get());
        self.aspetto_colori.set(!finiti && self.colora.get());
        self.colora_tra_poco();
    }

    /// Colora le righe che si vedono, appena GTK ha finito quello che sta facendo ma prima di disegnare.
    fn colora_tra_poco(self: &Rc<Self>) {
        if !self.colora.get() || self.coloro.replace(true) {
            return;
        }
        let debole = Rc::downgrade(self);
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(p) = debole.upgrade() {
                p.coloro.set(false);
                p.colora_vista();
            }
            glib::ControlFlow::Break
        });
    }

    fn colora_vista(&self) {
        for i in 0..2 {
            let tratti = self.tratti[i].borrow();
            // Se il testo è cambiato, questi colori sono di quello vecchio: tra poco arrivano i nuovi.
            if !self.colora.get() || self.da_leggere[i].get() || tratti.0 == 0 || tratti.0 != self.chiesti[i].get() {
                continue;
            }
            let quali = self.viste[i].righe_in_vista();
            let mut fatte = self.colorate[i].borrow_mut();
            // Il margine serve a non rifarlo a ogni scatto.
            let v = self.viste[i].righe_scoperte();
            if fatte.start <= v.start && v.end <= fatte.end {
                continue;
            }
            self.viste[i].colora(quali.clone(), &tratti.1);
            *fatte = quali;
        }
    }

    /// La scelta sta in Plancia: si rilegge quando la finestra torna davanti.
    pub fn rileggi_scelte(self: &Rc<Self>) {
        let si = impostazioni::colora_codice();
        if self.colora.replace(si) == si {
            return;
        }
        if si {
            self.chiedi_colori();
            return;
        }
        for (i, v) in self.viste.iter().enumerate() {
            v.colora(0..v.buffer().line_count() as usize, &[]);
            *self.colorate[i].borrow_mut() = 0..0;
        }
    }

    /// Il tema è cambiato: i colori vanno rifatti.
    pub fn ricolora(self: &Rc<Self>) {
        for c in &self.colorate {
            *c.borrow_mut() = 0..0;
        }
        self.colora_tra_poco();
    }

    /// Mette nelle due viste il testo del nucleo, da capo.
    fn riempi(self: &Rc<Self>) {
        self.interno.set(true);
        for lato in Lato::TUTTI {
            let b = self.viste[lato.i()].buffer();
            b.set_text(&self.c.borrow().documento(lato).testo_semplice());
            b.place_cursor(&b.start_iter());
            self.da_leggere[lato.i()].set(false);
        }
        self.interno.set(false);
        self.aggiorna();
    }

    fn leggi_tra_poco(self: &Rc<Self>) {
        if self.in_attesa.replace(true) {
            return;
        }
        let debole = Rc::downgrade(self);
        glib::timeout_add_local_once(PAUSA, move || {
            if let Some(p) = debole.upgrade() {
                p.in_attesa.set(false);
                p.leggi();
            }
        });
    }

    /// Porta nel nucleo quello che si è scritto nelle viste.
    fn leggi(self: &Rc<Self>) {
        let mut cambiato = false;
        for lato in Lato::TUTTI {
            if self.da_leggere[lato.i()].replace(false) {
                let b = self.viste[lato.i()].buffer();
                let testo = b.text(&b.start_iter(), &b.end_iter(), true);
                cambiato |= self.c.borrow_mut().scrivi(lato, &testo);
            }
        }
        if cambiato {
            self.corrente.set(None);
            self.aggiorna();
        }
    }

    /// Rifà in una vista il cambiamento fatto dal nucleo.
    fn applica(&self, k: &Cambio) {
        let b = self.viste[k.lato.i()].buffer();
        let mut nuovo = String::new();
        for r in &self.c.borrow().documento(k.lato).righe[k.da..k.da + k.messe] {
            nuovo.push_str(&r.testo);
            if r.fine != Fine::Niente {
                nuovo.push('\n');
            }
        }
        let a_riga = |n: usize| b.iter_at_line(n as i32).unwrap_or_else(|| b.end_iter());
        self.interno.set(true);
        let (mut da, mut a) = (a_riga(k.da), a_riga(k.da + k.tolte));
        b.delete(&mut da, &mut a);
        b.insert(&mut da, &nuovo);
        b.place_cursor(&a_riga(k.da));
        self.interno.set(false);
    }

    /// Ridisegna le differenze, i nomi e lo stato.
    fn aggiorna(self: &Rc<Self>) {
        let c = self.c.borrow();
        let mut fasce: [Vec<Fascia>; 2] = Default::default();
        let mut diverse: [Vec<(usize, Vec<Range<usize>>)>; 2] = Default::default();
        for b in c.blocchi() {
            let alto = b.righe[0].len().max(b.righe[1].len());
            for (i, f) in fasce.iter_mut().enumerate() {
                f.push(Fascia { righe: b.righe[i].clone(), vuote: alto - b.righe[i].len() });
            }
            for (x, y) in b.righe[0].clone().zip(b.righe[1].clone()) {
                let testo = |l: Lato, n: usize| c.documento(l).righe[n].testo.as_str();
                let [px, py] = parole(testo(Lato::Sx, x), testo(Lato::Dx, y), c.opzioni());
                diverse[0].push((x, px));
                diverse[1].push((y, py));
            }
        }
        for (lato, f) in Lato::TUTTI.into_iter().zip(fasce) {
            let i = lato.i();
            self.interno.set(true);
            self.viste[i].mostra(f, &diverse[i]);
            self.interno.set(false);
            let d = c.documento(lato);
            let punto = if c.modificato(lato) { "● " } else { "" };
            self.nomi[i].set_text(&format!("{punto}{}", d.percorso.display()));
            self.nomi[i].set_tooltip_text(Some(&d.percorso.to_string_lossy()));
            self.formati[i].set_text(&d.formato());
            let cifre = d.righe.len().max(1).to_string().len().max(3);
            let larga = self.viste[i].create_pango_layout(Some(&"0".repeat(cifre))).pixel_size().0;
            self.numeri[i].set_content_width(larga + 12);
        }
        let nome = |l: Lato| {
            c.documento(l).percorso.file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        let (a, b) = (nome(Lato::Sx), nome(Lato::Dx));
        let punto = if Lato::TUTTI.iter().any(|l| c.modificato(*l)) { "● " } else { "" };
        let titolo = if a == b { a } else { format!("{a} ↔ {b}") };
        self.finestra.set_title(Some(&format!("{punto}{titolo}")));
        let (annulla, ripeti) = (c.si_annulla(), c.si_ripete());
        drop(c);
        crate::finestra::abilita(&self.finestra, "annulla", annulla);
        crate::finestra::abilita(&self.finestra, "ripeti", ripeti);
        crate::finestra::abilita(&self.finestra, "salva", !punto.is_empty());
        self.scegli(self.corrente.get());
        self.chiedi_colori();
        self.ridisegna();
        self.ridisegna_dopo();
    }

    fn scegli(&self, quale: Option<usize>) {
        let c = self.c.borrow();
        let quale = quale.filter(|i| *i < c.blocchi().len());
        self.corrente.set(quale);
        if let Some(i) = quale {
            self.segno.set(c.blocchi()[i].righe[0].start);
        }
        for v in &self.viste {
            v.scegli(quale);
        }
        let quante = c.blocchi().len();
        let serie = self.serie.borrow();
        let esito = match (c.esito(), quale) {
            (Esito::Differenze(n), Some(i)) => {
                format!("{} · {TASTI}", con(Testo::DiN, &[&(i + 1).to_string(), &n.to_string()]))
            }
            (Esito::Differenze(n), None) => format!("{} · {TASTI}", n_differenze(n)),
            (Esito::Uguali, _) => t(Testo::Uguali).into(),
            (Esito::CambiaFormato, _) => t(Testo::CambiaFormato).into(),
            (Esito::UgualiIgnorando, _) => t(Testo::UgualiIgnorando).into(),
        };
        self.stato.set_text(&(esito + serie.as_deref().unwrap_or_default()));
        let altri = quante > 0 || serie.is_some();
        for (nome, si) in [
            ("precedente", altri),
            ("successiva", altri),
            ("tutto-dx", quante > 0),
            ("tutto-sx", quante > 0),
            ("copia-dx", quale.is_some()),
            ("copia-sx", quale.is_some()),
        ] {
            crate::finestra::abilita(&self.finestra, nome, si);
        }
        self.frecce.queue_draw();
    }

    /// Va alla differenza seguente o a quella prima, e la mostra. `false` se non ce ne sono altre;
    /// con altri file da guardare non si torna su quelle lasciate indietro.
    pub fn muovi(self: &Rc<Self>, avanti: bool) -> bool {
        self.leggi();
        let quale = {
            let c = self.c.borrow();
            let b = c.blocchi();
            let segno = self.segno.get();
            let torna = self.serie.borrow().is_none();
            match (self.corrente.get(), avanti) {
                (Some(i), true) => (i + 1 < b.len()).then_some(i + 1),
                (Some(i), false) => i.checked_sub(1),
                (None, true) => b
                    .iter()
                    .position(|b| b.righe[0].start >= segno)
                    .or(b.len().checked_sub(1).filter(|_| torna)),
                (None, false) => b
                    .iter()
                    .rposition(|b| b.righe[0].start < segno)
                    .or((torna && !b.is_empty()).then_some(0)),
            }
        };
        if let Some(i) = quale {
            self.mostra(i);
        }
        quale.is_some()
    }

    /// Arrivando da un altro file: la prima differenza, o l'ultima tornando indietro.
    pub fn arriva(self: &Rc<Self>, avanti: bool) {
        let n = self.c.borrow().blocchi().len();
        if n > 0 {
            self.mostra(if avanti { 0 } else { n - 1 });
        }
    }

    /// Il file fa parte di quelli diversi di due cartelle.
    pub fn in_serie(&self, posizione: String) {
        *self.serie.borrow_mut() = Some(posizione);
        self.scegli(self.corrente.get());
    }

    fn mostra(self: &Rc<Self>, i: usize) {
        self.scegli(Some(i));
        let righe = self.c.borrow().blocchi()[i].righe.clone();
        self.interno.set(true);
        for (n, v) in self.viste.iter().enumerate() {
            let b = v.buffer();
            let qui = b.iter_at_line(righe[n].start as i32).unwrap_or_else(|| b.end_iter());
            b.place_cursor(&qui);
        }
        self.interno.set(false);
        // Si scorre dalla parte che ha le righe: l'altra segue.
        let guida = if righe[0].is_empty() { 1 } else { 0 };
        let v = &self.viste[guida];
        v.scroll_to_mark(&v.buffer().get_insert(), 0.0, true, 0.0, 0.3);
    }

    pub fn copia(self: &Rc<Self>, da: Lato) {
        self.leggi();
        if let Some(i) = self.corrente.get() {
            self.copia_questa(i, da);
        }
    }

    fn copia_questa(self: &Rc<Self>, i: usize, da: Lato) {
        // Se c'era del testo appena scritto le differenze sono cambiate: meglio non copiare quella sbagliata.
        if self.da_leggere.iter().any(Cell::get) {
            self.leggi();
            return;
        }
        let riga = self.c.borrow().blocchi().get(i).map(|b| b.righe[0].start);
        let k = self.c.borrow_mut().copia(i, da);
        self.fatto(k);
        if let Some(r) = riga {
            self.segno.set(r);
        }
    }

    pub fn copia_tutto(self: &Rc<Self>, da: Lato) {
        self.leggi();
        let k = self.c.borrow_mut().copia_tutto(da);
        self.fatto(k);
    }

    pub fn annulla(self: &Rc<Self>) {
        self.leggi();
        let k = self.c.borrow_mut().annulla();
        self.fatto(k);
    }

    pub fn ripeti(self: &Rc<Self>) {
        self.leggi();
        let k = self.c.borrow_mut().ripeti();
        self.fatto(k);
    }

    fn fatto(self: &Rc<Self>, k: Option<Cambio>) {
        let Some(k) = k else { return };
        self.applica(&k);
        self.corrente.set(None);
        self.aggiorna();
        let v = &self.viste[k.lato.i()];
        v.scroll_to_mark(&v.buffer().get_insert(), 0.05, false, 0.0, 0.0);
        // Se si stava ancora scorrendo verso una differenza i due movimenti si disturbano, e ci si
        // ferma a metà: finiti tutti e due si controlla.
        let (debole, riga) = (v.downgrade(), k.da);
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(v) = debole.upgrade()
                && v.buffer().iter_at_mark(&v.buffer().get_insert()).line() == riga as i32
                && !v.righe_scoperte().contains(&riga)
            {
                v.scroll_to_mark(&v.buffer().get_insert(), 0.0, true, 0.0, 0.3);
            }
        });
    }

    pub fn opzioni(self: &Rc<Self>, o: Opzioni) {
        self.leggi();
        self.c.borrow_mut().scegli_opzioni(o);
        self.corrente.set(None);
        self.aggiorna();
    }

    pub fn modificata(self: &Rc<Self>) -> bool {
        self.leggi();
        let c = self.c.borrow();
        Lato::TUTTI.iter().any(|l| c.modificato(*l))
    }

    /// Salva le parti modificate. `false` se qualcosa non è stato salvato.
    pub async fn salva(self: &Rc<Self>) -> bool {
        self.leggi();
        let mut tutto = true;
        for lato in Lato::TUTTI {
            if !self.c.borrow().modificato(lato) {
                continue;
            }
            let mut esito = self.c.borrow_mut().salva(lato, false);
            if matches!(esito, Err(ErroreSalva::CambiatoSuDisco)) {
                let nome = self.c.borrow().documento(lato).percorso.display().to_string();
                let dettaglio = con(Testo::CambiatoDettaglio, &[&nome]);
                let bottoni = [Testo::NonFarlo, Testo::Sovrascrivi];
                if chiedi(&self.finestra, t(Testo::CambiatoSuDisco), &dettaglio, &bottoni).await != 1 {
                    tutto = false;
                    continue;
                }
                esito = self.c.borrow_mut().salva(lato, true);
            }
            if let Err(e) = esito {
                tutto = false;
                let c = self.c.borrow();
                let d = c.documento(lato);
                let perche = match e {
                    ErroreSalva::NonScrivibile(k) => {
                        con(Testo::NonScrivibile, &[d.codifica.nome(), &k.to_string()])
                    }
                    ErroreSalva::Io(e) => e.to_string(),
                    ErroreSalva::CambiatoSuDisco => t(Testo::CambiatoSuDisco).into(),
                };
                errore(&self.finestra, t(Testo::NonSalvato), &format!("{}\n{perche}", d.percorso.display()));
            }
        }
        self.aggiorna();
        tutto
    }

    pub fn percorsi(&self) -> (PathBuf, PathBuf) {
        let c = self.c.borrow();
        let p = |l: Lato| -> &Path { &c.documento(l).percorso };
        (p(Lato::Sx).into(), p(Lato::Dx).into())
    }

    // I disegni.

    /// Dove si vede una differenza: da `y` a `y` nel riquadro delle viste.
    fn visibile(&self, i: usize) -> (f64, f64) {
        let v = &self.viste[0];
        let (su, giu) = v.estremi(i);
        let y = |y: i32| v.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, y).1 as f64;
        (y(su), y(giu))
    }

    /// Le frecce stanno all'inizio della differenza, o in cima se l'inizio è già passato.
    fn posto_frecce(&self, i: usize, alta: f64) -> Option<f64> {
        let (su, giu) = self.visibile(i);
        let riga = self.viste[0].alta() as f64;
        (giu > 0.0 && su < alta).then(|| su.max(0.0).min(giu - riga))
    }

    fn freccia_in(&self, y: f64) -> Option<usize> {
        let riga = self.viste[0].alta() as f64;
        let alta = self.frecce.height() as f64;
        self.viste[0]
            .in_vista()
            .find(|&i| self.posto_frecce(i, alta).is_some_and(|p| (p..p + riga).contains(&y)))
    }

    fn disegna_frecce(&self, d: &gtk::DrawingArea, cr: &gtk::cairo::Context, larga: i32, alta: i32) {
        let colore = d.color();
        let riga = self.viste[0].alta() as f64;
        for i in self.viste[0].in_vista() {
            let Some(y) = self.posto_frecce(i, alta as f64) else { continue };
            let scelta = self.corrente.get() == Some(i);
            if scelta {
                cr.set_source_rgba(0.82, 0.38, 0.16, 0.35);
                cr.rectangle(2.0, y, larga as f64 - 4.0, riga);
                let _ = cr.fill();
            }
            cr.set_source_color(&colore.with_alpha(if scelta { 1.0 } else { 0.65 }));
            cr.set_line_width(2.0);
            let (m, l) = (y + riga / 2.0, larga as f64);
            for (coda, punta) in [(l / 2.0 - 8.0, 8.0), (l / 2.0 + 8.0, l - 8.0)] {
                let ala = if punta > coda { -5.0 } else { 5.0 };
                cr.move_to(coda, m);
                cr.line_to(punta, m);
                cr.move_to(punta + ala, m - 5.0);
                cr.line_to(punta, m);
                cr.line_to(punta + ala, m + 5.0);
                let _ = cr.stroke();
            }
        }
    }

    fn disegna_numeri(&self, lato: Lato, d: &gtk::DrawingArea, cr: &gtk::cairo::Context, larga: i32) {
        let v = &self.viste[lato.i()];
        let quante = self.c.borrow().documento(lato).righe.len();
        let visto = v.visible_rect();
        let prima = v.line_at_y(visto.y()).0.line().max(0) as usize;
        let testo = v.create_pango_layout(None);
        cr.set_source_color(&d.color().with_alpha(0.5));
        for n in prima..quante {
            let y = v.riga_y(n).0;
            if y > visto.y() + visto.height() {
                break;
            }
            testo.set_text(&(n + 1).to_string());
            let dove = v.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, y).1;
            cr.move_to((larga - 6 - testo.pixel_size().0) as f64, dove as f64);
            pangocairo::functions::show_layout(cr, &testo);
        }
    }

    /// Tutto il confronto in piccolo: dove sono le differenze, e la parte che si vede.
    fn disegna_mappa(&self, cr: &gtk::cairo::Context, larga: i32, alta: i32) {
        let c = self.c.borrow();
        // Le righe affiancate: quelle di sinistra più i vuoti.
        let vuote = |b: &riscontro_nucleo::Blocco| b.righe[1].len().saturating_sub(b.righe[0].len());
        let totale = c.documento(Lato::Sx).righe.len() + c.blocchi().iter().map(vuote).sum::<usize>();
        let v = self.scorrono[1].vadjustment();
        let (larga, alta) = (larga as f64, alta as f64);
        // Un testo corto non riempie la finestra: la mappa segue la stessa misura.
        let contenuto = (totale as f64 * self.viste[0].alta() as f64).max(1.0);
        let scala = alta * (contenuto / v.upper().max(contenuto)) / totale.max(1) as f64;
        let mut in_piu = 0;
        for (i, b) in c.blocchi().iter().enumerate() {
            let y = (b.righe[0].start + in_piu) as f64 * scala;
            let h = b.righe[0].len().max(b.righe[1].len()) as f64 * scala;
            in_piu += vuote(b);
            if self.corrente.get() == Some(i) {
                cr.set_source_rgb(0.82, 0.38, 0.16);
            } else {
                cr.set_source_rgba(0.93, 0.62, 0.16, 0.85);
            }
            cr.rectangle(3.0, y, larga - 6.0, h.max(2.0));
            let _ = cr.fill();
        }
        if v.upper() > v.page_size() {
            let y = v.value() / v.upper() * alta;
            cr.set_source_color(&self.mappa.color().with_alpha(0.6));
            cr.set_line_width(1.0);
            cr.rectangle(0.5, y + 0.5, larga - 1.0, v.page_size() / v.upper() * alta - 1.0);
            let _ = cr.stroke();
        }
    }
}

/// Alt e le frecce le vuole anche il testo (muovono le parole): qui servono alle differenze.
pub fn scorciatoie(app: &gtk::Application) {
    for (azione, tasti) in [
        ("win.precedente", &["<Alt>Up", "<Alt>KP_Up", "<Shift>F8"][..]),
        ("win.successiva", &["<Alt>Down", "<Alt>KP_Down", "F8"]),
        ("win.copia-dx", &["<Alt>Right", "<Alt>KP_Right"]),
        ("win.copia-sx", &["<Alt>Left", "<Alt>KP_Left"]),
        ("win.annulla", &["<Control>z"]),
        ("win.ripeti", &["<Control>y", "<Control><Shift>z"]),
        ("win.salva", &["<Control>s"]),
    ] {
        app.set_accels_for_action(azione, tasti);
    }
}
