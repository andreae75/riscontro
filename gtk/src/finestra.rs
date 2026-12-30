//! La finestra: all'inizio si scelgono i due file o le due cartelle, poi c'è il confronto.
//! La barra in alto cambia con quello che si guarda.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use riscontro_nucleo::cartelle::{Ignora, stesso_contenuto};
use riscontro_nucleo::lingua::{con, posizione};
use riscontro_nucleo::{Codifica, Documento, ErroreApri, Lato, Opzioni, Serie, Testo, impostazioni, t};

use crate::{cartelle, testo};

pub const APP_ID: &str = "io.github.andreae75.Riscontro";

const CSS: &str = "
.riscontro-testa { padding: 6px 10px; }
.riscontro-stato { padding: 6px 10px; }
";

enum Contenuto {
    Inizio,
    Testo(Rc<testo::Pagina>),
    Cartelle(Rc<cartelle::Pagina>),
    /// Due file che non sono testo.
    Altro(PathBuf, PathBuf),
}

pub struct Finestra {
    finestra: gtk::ApplicationWindow,
    pila: gtk::Stack,
    campi: [gtk::Entry; 2],
    avviso: gtk::Label,
    contenuto: RefCell<Contenuto>,
    /// I pulsanti dei due tipi di confronto, da mostrare quando servono.
    del_testo: Vec<gtk::Widget>,
    delle_copie: Vec<gtk::Widget>,
    menu: gtk::MenuButton,
    muovi: gtk::Widget,
    /// Se i file vengono da due cartelle: gli altri da guardare, e dove segnare quelli visti.
    serie: RefCell<Option<(Serie, cartelle::Aperti)>>,
    /// Si sta passando a un altro file, magari con una domanda aperta.
    passo: Cell<bool>,
    /// Quale campo riempie il prossimo file trascinato.
    prossimo: Cell<usize>,
}

thread_local! {
    /// Le finestre aperte: le tiene in vita finché non le si chiude.
    static APERTE: RefCell<Vec<Rc<Finestra>>> = const { RefCell::new(Vec::new()) };
}

pub fn abilita(f: &gtk::ApplicationWindow, azione: &str, si: bool) {
    if let Some(a) = f.lookup_action(azione).and_downcast::<gio::SimpleAction>() {
        a.set_enabled(si);
    }
}

pub fn errore(f: &gtk::ApplicationWindow, titolo: &str, dettaglio: &str) {
    let d = gtk::AlertDialog::builder().modal(true).message(titolo).detail(dettaglio);
    d.buttons([t(Testo::Chiudi)]).build().show(Some(f));
}

/// Una domanda. Il primo pulsante è quello di Esc e quello predefinito: non fa danni.
pub async fn chiedi(f: &gtk::ApplicationWindow, titolo: &str, dettaglio: &str, bottoni: &[Testo]) -> i32 {
    let nomi: Vec<&str> = bottoni.iter().map(|b| t(*b)).collect();
    let d = gtk::AlertDialog::builder()
        .modal(true)
        .message(titolo)
        .detail(dettaglio)
        .buttons(nomi)
        .cancel_button(0)
        .default_button(0)
        .build();
    d.choose_future(Some(f)).await.unwrap_or(0)
}

fn bottone(icona: &str, aiuto: Testo, azione: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icona);
    b.set_tooltip_text(Some(t(aiuto)));
    b.set_action_name(Some(azione));
    b
}

fn uniti(bottoni: &[&gtk::Button]) -> gtk::Box {
    let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    s.add_css_class("linked");
    for b in bottoni {
        s.append(*b);
    }
    s
}

fn stile() {
    thread_local! { static FATTO: Cell<bool> = const { Cell::new(false) }; }
    if FATTO.replace(true) {
        return;
    }
    if let Some(schermo) = gdk::Display::default() {
        let css = gtk::CssProvider::new();
        css.load_from_string(CSS);
        gtk::style_context_add_provider_for_display(&schermo, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// Una finestra nuova, con la scelta di che cosa confrontare.
pub fn nuova(app: &gtk::Application) -> Rc<Finestra> {
    stile();
    testo::scorciatoie(app);
    app.set_accels_for_action("win.nuovo", &["<Control>n"]);
    app.set_accels_for_action("win.ricarica", &["F5"]);
    app.set_accels_for_action("window.close", &["<Control>w", "<Control>q"]);

    let finestra = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Riscontro")
        .icon_name(APP_ID)
        .default_width(1200)
        .default_height(800)
        .build();

    // La pagina iniziale.
    let inizio = gtk::Box::new(gtk::Orientation::Vertical, 14);
    inizio.set_valign(gtk::Align::Center);
    inizio.set_halign(gtk::Align::Center);
    inizio.set_margin_start(24);
    inizio.set_margin_end(24);
    let icona = gtk::Image::from_icon_name(APP_ID);
    icona.set_pixel_size(96);
    inizio.append(&icona);
    let invito = gtk::Label::new(Some(t(Testo::Invito)));
    invito.add_css_class("title-2");
    inizio.append(&invito);
    let cosa = gtk::Label::new(Some(t(Testo::Trascina)));
    cosa.add_css_class("dim-label");
    inizio.append(&cosa);
    let griglia = gtk::Grid::new();
    griglia.set_row_spacing(8);
    griglia.set_column_spacing(8);
    let campi = [gtk::Entry::new(), gtk::Entry::new()];
    let mut scelte = Vec::new();
    for (i, campo) in campi.iter().enumerate() {
        campo.set_width_chars(52);
        campo.set_hexpand(true);
        let nome = gtk::Label::new(Some(t(if i == 0 { Testo::Sinistra } else { Testo::Destra })));
        nome.set_xalign(0.0);
        nome.set_mnemonic_widget(Some(campo));
        campo.update_relation(&[gtk::accessible::Relation::LabelledBy(&[nome.upcast_ref()])]);
        let file = gtk::Button::with_label(t(Testo::File));
        let cartella = gtk::Button::with_label(t(Testo::Cartella));
        griglia.attach(&nome, 0, i as i32, 1, 1);
        griglia.attach(campo, 1, i as i32, 1, 1);
        griglia.attach(&file, 2, i as i32, 1, 1);
        griglia.attach(&cartella, 3, i as i32, 1, 1);
        scelte.push((file, false, i));
        scelte.push((cartella, true, i));
    }
    inizio.append(&griglia);
    let avviso = gtk::Label::new(None);
    avviso.add_css_class("error");
    avviso.set_wrap(true);
    avviso.set_visible(false);
    inizio.append(&avviso);
    let sotto = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    sotto.set_halign(gtk::Align::Center);
    let scambia = gtk::Button::with_label(t(Testo::Scambia));
    let confronta = gtk::Button::with_label(t(Testo::Confronta));
    confronta.add_css_class("suggested-action");
    sotto.append(&scambia);
    sotto.append(&confronta);
    inizio.append(&sotto);

    let pila = gtk::Stack::new();
    pila.add_named(&inizio, Some("inizio"));
    finestra.set_child(Some(&pila));

    // La barra in alto.
    let barra = gtk::HeaderBar::new();
    let nuovo = bottone("document-new-symbolic", Testo::Nuovo, "win.nuovo");
    let muovi = uniti(&[
        &bottone("go-up-symbolic", Testo::Precedente, "win.precedente"),
        &bottone("go-down-symbolic", Testo::Successiva, "win.successiva"),
    ]);
    let copie = uniti(&[
        &bottone("go-previous-symbolic", Testo::CopiaSx, "win.copia-sx"),
        &bottone("go-next-symbolic", Testo::CopiaDx, "win.copia-dx"),
    ]);
    let indietro = uniti(&[
        &bottone("edit-undo-symbolic", Testo::Annulla, "win.annulla"),
        &bottone("edit-redo-symbolic", Testo::Ripeti, "win.ripeti"),
    ]);
    let salva = bottone("document-save-symbolic", Testo::Salva, "win.salva");
    let ricarica = bottone("view-refresh-symbolic", Testo::Ricarica, "win.ricarica");
    let menu = gtk::MenuButton::new();
    menu.set_icon_name("open-menu-symbolic");
    menu.set_tooltip_text(Some(t(Testo::Opzioni)));
    barra.pack_start(&nuovo);
    barra.pack_start(&muovi);
    barra.pack_start(&copie);
    barra.pack_start(&indietro);
    barra.pack_end(&bottone("emblem-system-symbolic", Testo::Impostazioni, "win.impostazioni"));
    barra.pack_end(&menu);
    barra.pack_end(&ricarica);
    barra.pack_end(&salva);
    finestra.set_titlebar(Some(&barra));

    let f = Rc::new(Finestra {
        finestra,
        pila,
        campi,
        avviso,
        contenuto: RefCell::new(Contenuto::Inizio),
        del_testo: vec![indietro.upcast(), salva.upcast()],
        muovi: muovi.upcast(),
        serie: RefCell::default(),
        passo: Cell::new(false),
        delle_copie: vec![copie.upcast(), ricarica.upcast()],
        menu,
        prossimo: Cell::new(0),
    });
    f.azioni();

    for (b, cartella, i) in scelte {
        let debole = Rc::downgrade(&f);
        b.connect_clicked(move |_| {
            if let Some(f) = debole.upgrade() {
                glib::spawn_future_local(async move { f.sfoglia(i, cartella).await });
            }
        });
    }
    let debole = Rc::downgrade(&f);
    scambia.connect_clicked(move |_| {
        if let Some(f) = debole.upgrade() {
            let (a, b) = (f.campi[0].text(), f.campi[1].text());
            f.campi[0].set_text(&b);
            f.campi[1].set_text(&a);
        }
    });
    let debole = Rc::downgrade(&f);
    confronta.connect_clicked(move |_| {
        if let Some(f) = debole.upgrade() {
            f.dai_campi();
        }
    });
    for c in &f.campi {
        let debole = Rc::downgrade(&f);
        c.connect_activate(move |_| {
            if let Some(f) = debole.upgrade() {
                f.dai_campi();
            }
        });
    }

    // Due file insieme si confrontano subito; uno alla volta riempiono prima un campo e poi l'altro.
    let lascia = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    lascia.set_propagation_phase(gtk::PropagationPhase::Capture);
    let debole = Rc::downgrade(&f);
    lascia.connect_drop(move |_, valore, _, _| {
        let (Some(f), Ok(file)) = (debole.upgrade(), valore.get::<gdk::FileList>()) else {
            return false;
        };
        let percorsi: Vec<_> = file.files().iter().filter_map(|x| x.path()).collect();
        match &percorsi[..] {
            [a, b, ..] => f.apri(a.clone(), b.clone()),
            [_] => f.prepara(&percorsi),
            [] => return false,
        }
        true
    });
    inizio.add_controller(lascia);

    let debole = Rc::downgrade(&f);
    f.finestra.connect_close_request(move |_| {
        let Some(f) = debole.upgrade() else { return glib::Propagation::Proceed };
        let da_salvare = matches!(&*f.contenuto.borrow(), Contenuto::Testo(p) if p.modificata());
        if da_salvare {
            glib::spawn_future_local(async move {
                if f.lascia().await {
                    f.via();
                    f.finestra.destroy();
                }
            });
            return glib::Propagation::Stop;
        }
        f.via();
        glib::Propagation::Proceed
    });

    let debole = Rc::downgrade(&f);
    f.finestra.connect_is_active_notify(move |w| {
        if let Some(f) = debole.upgrade().filter(|_| w.is_active()) {
            f.sul_testo(|p| p.rileggi_scelte());
        }
    });
    if let Some(s) = gtk::Settings::default() {
        for quale in ["gtk-application-prefer-dark-theme", "gtk-theme-name"] {
            let debole = Rc::downgrade(&f);
            s.connect_notify_local(Some(quale), move |_, _| {
                if let Some(f) = debole.upgrade() {
                    f.sul_testo(|p| p.ricolora());
                }
            });
        }
    }

    APERTE.with_borrow_mut(|a| a.push(f.clone()));
    f.barra();
    f.finestra.present();
    f
}

impl Finestra {
    /// La finestra si chiude.
    fn via(self: &Rc<Self>) {
        if let Contenuto::Cartelle(p) = &*self.contenuto.borrow() {
            p.ferma();
        }
        APERTE.with_borrow_mut(|a| a.retain(|x| !Rc::ptr_eq(x, self)));
    }

    fn azioni(self: &Rc<Self>) {
        let azione = |nome: &str, fai: fn(&Rc<Finestra>)| {
            let a = gio::SimpleAction::new(nome, None);
            let debole = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(f) = debole.upgrade() {
                    fai(&f);
                }
            });
            self.finestra.add_action(&a);
        };
        azione("nuovo", |f| {
            if let Some(app) = f.finestra.application() {
                nuova(&app);
            }
        });
        azione("impostazioni", |f| {
            if !rustbox::plancia::apri("riscontro") {
                errore(&f.finestra, t(Testo::NonSiApre), "Plancia");
            }
        });
        azione("ricarica", |f| {
            let f = f.clone();
            glib::spawn_future_local(async move { f.ricarica().await });
        });
        azione("precedente", |f| f.muovi(false));
        azione("successiva", |f| f.muovi(true));
        azione("tutto-dx", |f| f.sul_testo(|p| p.copia_tutto(Lato::Sx)));
        azione("tutto-sx", |f| f.sul_testo(|p| p.copia_tutto(Lato::Dx)));
        azione("annulla", |f| f.sul_testo(|p| p.annulla()));
        azione("ripeti", |f| f.sul_testo(|p| p.ripeti()));
        azione("copia-dx", |f| f.copia(Lato::Sx));
        azione("copia-sx", |f| f.copia(Lato::Dx));
        azione("salva", |f| {
            f.sul_testo(|p| {
                let p = p.clone();
                glib::spawn_future_local(async move {
                    p.salva().await;
                });
            })
        });

        let g = impostazioni::ignora();
        let o = g.testo;
        for (nome, valore) in [
            ("ignora-a-capo", g.a_capo),
            ("ignora-spazi", o.ignora_spazi),
            ("ignora-maiuscole", o.ignora_maiuscole),
            ("mostra-uguali", impostazioni::mostra_uguali()),
        ] {
            let a = gio::SimpleAction::new_stateful(nome, None, &valore.to_variant());
            let debole = Rc::downgrade(self);
            a.connect_change_state(move |a, v| {
                let (Some(v), Some(f)) = (v, debole.upgrade()) else { return };
                a.set_state(v);
                f.scelta_cambiata(a.name() == "mostra-uguali");
            });
            self.finestra.add_action(&a);
        }
    }

    fn acceso(&self, azione: &str) -> bool {
        self.finestra.action_state(azione).and_then(|v| v.get::<bool>()).unwrap_or(false)
    }

    fn opzioni(&self) -> Opzioni {
        Opzioni {
            ignora_spazi: self.acceso("ignora-spazi"),
            ignora_maiuscole: self.acceso("ignora-maiuscole"),
        }
    }

    fn scelta_cambiata(&self, delle_cartelle: bool) {
        if delle_cartelle {
            let si = self.acceso("mostra-uguali");
            impostazioni::ricorda_mostra_uguali(si);
            if let Contenuto::Cartelle(p) = &*self.contenuto.borrow() {
                p.mostra_uguali(si);
            }
        } else {
            if let Contenuto::Cartelle(p) = &*self.contenuto.borrow() {
                let ignora = Ignora { a_capo: self.acceso("ignora-a-capo"), testo: self.opzioni() };
                impostazioni::ricorda_ignora(ignora);
                p.ignora(ignora);
                return;
            }
            impostazioni::ricorda_opzioni(self.opzioni());
            self.sul_testo(|p| p.opzioni(self.opzioni()));
        }
    }

    fn sul_testo(&self, fai: impl FnOnce(&Rc<testo::Pagina>)) {
        // La pagina si prende e si lascia andare il prestito: quello che fa può cambiare la finestra.
        let p = match &*self.contenuto.borrow() {
            Contenuto::Testo(p) => p.clone(),
            _ => return,
        };
        fai(&p);
    }

    fn muovi(self: &Rc<Self>, avanti: bool) {
        let p = match &*self.contenuto.borrow() {
            Contenuto::Inizio => return,
            Contenuto::Testo(p) => Some(p.clone()),
            Contenuto::Altro(..) => None,
            Contenuto::Cartelle(p) => return p.clone().muovi(avanti),
        };
        if !p.is_some_and(|p| p.muovi(avanti)) {
            glib::spawn_future_local(self.clone().passa(avanti));
        }
    }

    /// Finite le differenze di questo file, il prossimo tra quelli diversi delle due cartelle.
    async fn passa(self: Rc<Self>, avanti: bool) {
        let ce_n_e = self.serie.borrow().as_ref().is_some_and(|s| s.0.ce_n_e(avanti));
        if !ce_n_e || self.passo.replace(true) {
            return;
        }
        if self.lascia().await {
            let file = self.serie.borrow_mut().as_mut().and_then(|(s, visti)| {
                let si = s.passa(avanti);
                visti.borrow_mut().insert(s.voce().into());
                si.then(|| s.file())
            });
            if let Some([a, b]) = file {
                self.apri_questi(a, b);
                self.sul_testo(|p| p.arriva(avanti));
            }
        }
        self.passo.set(false);
    }

    fn copia(&self, da: Lato) {
        self.sul_testo(|p| p.copia(da));
        let p = match &*self.contenuto.borrow() {
            Contenuto::Cartelle(p) => p.clone(),
            _ => return,
        };
        glib::spawn_future_local(p.copia(da));
    }

    /// Mostra solo i pulsanti che servono qui.
    fn barra(&self) {
        let c = self.contenuto.borrow();
        let testo = matches!(*c, Contenuto::Testo(_));
        let cartelle = matches!(*c, Contenuto::Cartelle(_));
        for w in &self.del_testo {
            w.set_visible(testo);
        }
        for w in &self.delle_copie {
            w.set_visible(testo || cartelle);
        }
        self.muovi.set_visible(testo || cartelle || self.serie.borrow().is_some());
        self.menu.set_visible(testo || cartelle);
        let m = gio::Menu::new();
        if testo {
            let copie = gio::Menu::new();
            copie.append(Some(t(Testo::TuttoDx)), Some("win.tutto-dx"));
            copie.append(Some(t(Testo::TuttoSx)), Some("win.tutto-sx"));
            m.append_section(None, &copie);
            let ignora = gio::Menu::new();
            ignora.append(Some(t(Testo::IgnoraSpazi)), Some("win.ignora-spazi"));
            ignora.append(Some(t(Testo::IgnoraMaiuscole)), Some("win.ignora-maiuscole"));
            m.append_section(None, &ignora);
        } else {
            m.append(Some(t(Testo::MostraUguali)), Some("win.mostra-uguali"));
            let ignora = gio::Menu::new();
            ignora.append(Some(t(Testo::IgnoraACapo)), Some("win.ignora-a-capo"));
            ignora.append(Some(t(Testo::IgnoraSpazi)), Some("win.ignora-spazi"));
            ignora.append(Some(t(Testo::IgnoraMaiuscole)), Some("win.ignora-maiuscole"));
            m.append_section(None, &ignora);
        }
        self.menu.set_menu_model(Some(&m));
    }

    async fn sfoglia(&self, i: usize, cartella: bool) {
        let d = gtk::FileDialog::builder().modal(true).build();
        let scelto = if cartella {
            d.select_folder_future(Some(&self.finestra)).await
        } else {
            d.open_future(Some(&self.finestra)).await
        };
        if let Some(p) = scelto.ok().and_then(|f| f.path()) {
            self.campi[i].set_text(&p.to_string_lossy());
        }
    }

    /// Riempie i campi, senza ancora confrontare.
    pub fn prepara(&self, percorsi: &[PathBuf]) {
        for p in percorsi {
            let i = self.prossimo.get();
            self.campi[i].set_text(&p.to_string_lossy());
            self.prossimo.set(1 - i);
        }
    }

    fn avvisa(&self, testo: &str) {
        self.avviso.set_text(testo);
        self.avviso.set_visible(!testo.is_empty());
    }

    fn dai_campi(self: &Rc<Self>) {
        let [a, b] = self.campi.each_ref().map(|c| PathBuf::from(c.text().trim()));
        if a.as_os_str().is_empty() || b.as_os_str().is_empty() {
            self.avvisa(t(Testo::Trascina));
            return;
        }
        // Qui un nome che non esiste è quasi certamente un errore di battitura.
        if let Some(p) = [&a, &b].into_iter().find(|p| !p.exists()) {
            self.avvisa(&con(Testo::NonEsiste, &[&p.to_string_lossy()]));
            return;
        }
        self.apri(a, b);
    }

    /// Confronta due file o due cartelle.
    pub fn apri(self: &Rc<Self>, a: PathBuf, b: PathBuf) {
        *self.serie.borrow_mut() = None;
        self.apri_questi(a, b);
    }

    /// Uno dei file diversi di due cartelle: da qui si passa agli altri.
    pub fn apri_serie(self: &Rc<Self>, serie: Serie, visti: cartelle::Aperti) {
        let [a, b] = serie.file();
        *self.serie.borrow_mut() = Some((serie, visti));
        self.apri_questi(a, b);
    }

    fn apri_questi(self: &Rc<Self>, mut a: PathBuf, mut b: PathBuf) {
        self.avvisa("");
        for (c, p) in self.campi.iter().zip([&a, &b]) {
            c.set_text(&p.to_string_lossy());
        }
        // Un file contro una cartella: si prende il file con lo stesso nome lì dentro.
        let originali = (a.clone(), b.clone());
        for (cartella, file) in [(&mut a, originali.1), (&mut b, originali.0)] {
            if cartella.is_dir() && file.is_file() {
                let dentro = file.file_name().map(|n| cartella.join(n)).filter(|p| p.is_file());
                match dentro {
                    Some(p) => *cartella = p,
                    None => return self.avvisa(t(Testo::FileECartella)),
                }
            }
        }
        if a.is_dir() && b.is_dir() {
            let p = cartelle::Pagina::nuova(&self.finestra, a, b);
            self.mostra(&p.radice.clone(), Contenuto::Cartelle(p));
            return;
        }
        let (ca, cb) = (a.exists(), b.exists());
        if !ca && !cb {
            return self.avvisa(&con(Testo::NonEsiste, &[&a.to_string_lossy()]));
        }
        let leggi = |p: &Path, c_e: bool| {
            if c_e { Documento::apri(p) } else { Ok(Documento::vuoto(p, Codifica::Utf8)) }
        };
        match (leggi(&a, ca), leggi(&b, cb)) {
            (Ok(mut da), Ok(mut db)) => {
                // Il file che nascerà prende la codifica dell'altro.
                if !ca {
                    da.codifica = db.codifica;
                }
                if !cb {
                    db.codifica = da.codifica;
                }
                let p = testo::Pagina::nuova(&self.finestra, da, db, self.opzioni());
                if let Some((s, _)) = &*self.serie.borrow() {
                    p.in_serie(posizione(Some(s)));
                }
                self.mostra(&p.radice.clone(), Contenuto::Testo(p));
            }
            (Err(ErroreApri::Io(e)), _) => {
                self.avvisa(&format!("{}: {} ({e})", t(Testo::NonSiApre), a.display()));
            }
            (_, Err(ErroreApri::Io(e))) => {
                self.avvisa(&format!("{}: {} ({e})", t(Testo::NonSiApre), b.display()));
            }
            _ => self.non_testo(a, b),
        }
    }

    /// Due file che non sono testo: si dice solo se sono uguali.
    fn non_testo(self: &Rc<Self>, a: PathBuf, b: PathBuf) {
        let s = gtk::Box::new(gtk::Orientation::Vertical, 12);
        s.set_valign(gtk::Align::Center);
        s.set_margin_start(24);
        s.set_margin_end(24);
        let esito = gtk::Label::new(Some("…"));
        esito.add_css_class("title-2");
        let perche = gtk::Label::new(Some(t(Testo::NonTesto)));
        perche.add_css_class("dim-label");
        perche.set_wrap(true);
        s.append(&esito);
        s.append(&perche);
        for p in [&a, &b] {
            let l = gtk::Label::new(Some(&p.to_string_lossy()));
            l.set_ellipsize(gtk::pango::EllipsizeMode::Start);
            s.append(&l);
        }
        // Resterebbe il titolo del file di prima.
        self.finestra.set_title(a.file_name().and_then(|n| n.to_str()).or(Some("Riscontro")));
        self.mostra(&s, Contenuto::Altro(a.clone(), b.clone()));
        for quale in ["precedente", "successiva"] {
            abilita(&self.finestra, quale, self.serie.borrow().is_some());
        }
        glib::spawn_future_local(async move {
            let uguali =
                gio::spawn_blocking(move || stesso_contenuto(&a, &b, &AtomicBool::new(false))).await;
            esito.set_text(&match uguali {
                Ok(Ok(true)) => t(Testo::BinariUguali).to_string(),
                Ok(Ok(false)) => t(Testo::BinariDiversi).to_string(),
                Ok(Err(e)) => format!("{}: {e}", t(Testo::NonSiApre)),
                Err(_) => t(Testo::NonSiApre).to_string(),
            });
        });
    }

    fn mostra(&self, pagina: &impl IsA<gtk::Widget>, contenuto: Contenuto) {
        if let Some(prima) = self.pila.child_by_name("confronto") {
            self.pila.remove(&prima);
        }
        self.pila.add_named(pagina, Some("confronto"));
        self.pila.set_visible_child_name("confronto");
        *self.contenuto.borrow_mut() = contenuto;
        self.barra();
    }

    /// Prima di lasciare il confronto: salvare? `false` se ci si ripensa.
    async fn lascia(&self) -> bool {
        let p = match &*self.contenuto.borrow() {
            Contenuto::Testo(p) if p.modificata() => p.clone(),
            _ => return true,
        };
        let bottoni = [Testo::NonFarlo, Testo::NonSalvare, Testo::SalvaBottone];
        match chiedi(&self.finestra, t(Testo::SalvareModifiche), t(Testo::SalvareDettaglio), &bottoni).await {
            1 => true,
            2 => p.salva().await,
            _ => false,
        }
    }

    async fn ricarica(self: Rc<Self>) {
        if !self.lascia().await {
            return;
        }
        let percorsi = match &*self.contenuto.borrow() {
            Contenuto::Inizio => return,
            Contenuto::Testo(p) => p.percorsi(),
            Contenuto::Altro(a, b) => (a.clone(), b.clone()),
            Contenuto::Cartelle(p) => return p.ricarica(),
        };
        self.apri_questi(percorsi.0, percorsi.1);
    }
}
