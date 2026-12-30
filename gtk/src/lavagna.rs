//! Un `TextView` che sotto al testo colora le differenze, e lascia un vuoto tratteggiato
//! dove dall'altra parte ci sono righe in più. Così le due parti restano allineate.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use riscontro_nucleo::sintassi::{Genere, Tratti};

/// Una differenza vista da una parte sola.
#[derive(Clone, Debug)]
pub struct Fascia {
    pub righe: Range<usize>,
    /// Quante righe vuote servono qui per pareggiare l'altra parte.
    pub vuote: usize,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Lavagna {
        pub fasce: RefCell<Vec<Fascia>>,
        pub corrente: Cell<Option<usize>>,
        pub alta: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Lavagna {
        const NAME: &'static str = "RiscontroLavagna";
        type Type = super::Lavagna;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for Lavagna {}
    impl WidgetImpl for Lavagna {}
    impl TextViewImpl for Lavagna {
        fn snapshot_layer(&self, strato: gtk::TextViewLayer, s: gtk::Snapshot) {
            if strato == gtk::TextViewLayer::BelowText {
                self.colora(&s);
            }
            self.parent_snapshot_layer(strato, s);
        }
    }

    impl Lavagna {
        fn colora(&self, s: &gtk::Snapshot) {
            let vista = self.obj();
            let v = vista.visible_rect();
            // Fino ai bordi: il margine del testo si colora anche lui.
            let (x, larga) = (v.x() as f32 - 20.0, v.width() as f32 + 40.0);
            let area = |da: i32, a: i32| graphene::Rect::new(x, da as f32, larga, (a - da) as f32);
            for i in vista.in_vista() {
                let (testo, vuoto) = vista.posto(i);
                let scelta = self.corrente.get() == Some(i);
                if testo.1 > testo.0 {
                    let forza = if scelta { 0.42 } else { 0.20 };
                    s.append_color(&gdk::RGBA::new(0.93, 0.62, 0.16, forza), &area(testo.0, testo.1));
                }
                if vuoto.1 > vuoto.0 {
                    let r = area(vuoto.0, vuoto.1);
                    let forza = if scelta { 0.34 } else { 0.18 };
                    let grigio = gdk::RGBA::new(0.5, 0.5, 0.5, forza);
                    let niente = gdk::RGBA::new(0.5, 0.5, 0.5, forza * 0.35);
                    s.append_repeating_linear_gradient(
                        &r,
                        &graphene::Point::new(0.0, 0.0),
                        &graphene::Point::new(6.0, 6.0),
                        &[
                            gsk::ColorStop::new(0.0, grigio),
                            gsk::ColorStop::new(0.5, grigio),
                            gsk::ColorStop::new(0.5, niente),
                            gsk::ColorStop::new(1.0, niente),
                        ],
                    );
                }
                if scelta {
                    let bordo = gdk::RGBA::new(0.82, 0.38, 0.16, 1.0);
                    let (su, giu) = vista.estremi(i);
                    s.append_color(&bordo, &area(su, su + 2));
                    s.append_color(&bordo, &area(giu - 2, giu));
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Lavagna(ObjectSubclass<imp::Lavagna>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

fn nome_di(g: Genere) -> String {
    format!("{g:?}")
}

impl Lavagna {
    pub fn nuova() -> Self {
        let v: Self = glib::Object::new();
        v.set_monospace(true);
        v.set_left_margin(8);
        v.set_right_margin(8);
        v.set_hexpand(true);
        v.set_vexpand(true);
        // Annulla e ripeti li tiene il nucleo, che conosce tutte e due le parti.
        v.buffer().set_enable_undo(false);
        for g in Genere::TUTTI {
            v.buffer().tag_table().add(&gtk::TextTag::new(Some(&nome_di(g))));
        }
        let parola = gtk::TextTag::builder()
            .name("parola")
            .background_rgba(&gdk::RGBA::new(0.88, 0.36, 0.10, 0.50))
            .build();
        v.buffer().tag_table().add(&parola);
        v
    }

    /// L'altezza di una riga.
    pub fn alta(&self) -> i32 {
        self.imp().alta.get().max(1)
    }

    fn inizio_riga(&self, riga: usize) -> gtk::TextIter {
        let b = self.buffer();
        b.iter_at_line(riga as i32).unwrap_or_else(|| b.end_iter())
    }

    /// Da dove a dove sta una riga, in coordinate del testo, vuoti compresi.
    pub fn riga_y(&self, riga: usize) -> (i32, i32) {
        let (y, alta) = self.line_yrange(&self.inizio_riga(riga));
        (y, y + alta)
    }

    /// Le differenze che si vedono adesso (più una prima e una dopo): con migliaia di
    /// differenze non si può guardarle tutte a ogni disegno.
    pub fn in_vista(&self) -> Range<usize> {
        let v = self.visible_rect();
        let prima = self.line_at_y(v.y()).0.line().max(0) as usize;
        let ultima = self.line_at_y(v.y() + v.height()).0.line().max(0) as usize;
        let fasce = self.imp().fasce.borrow();
        let da = fasce.partition_point(|f| f.righe.end < prima);
        let a = fasce.partition_point(|f| f.righe.start <= ultima + 1);
        da.saturating_sub(1)..a.max(da)
    }

    /// Dove stanno le righe di una differenza, e dove il vuoto che le segue.
    fn posto(&self, i: usize) -> ((i32, i32), (i32, i32)) {
        let fasce = self.imp().fasce.borrow();
        let Some(f) = fasce.get(i) else { return ((0, 0), (0, 0)) };
        let vuoto = f.vuote as i32 * self.alta();
        if f.righe.end == 0 {
            // Prima della prima riga: è il margine in alto.
            return ((-vuoto, -vuoto), (-vuoto, 0));
        }
        let giu = self.riga_y(f.righe.end - 1).1;
        let fine = giu - vuoto;
        let su = if f.righe.is_empty() { fine } else { self.riga_y(f.righe.start).0 };
        ((su, fine), (fine, giu))
    }

    /// Da dove a dove arriva una differenza, in coordinate del testo.
    pub fn estremi(&self, i: usize) -> (i32, i32) {
        let (testo, vuoto) = self.posto(i);
        (testo.0.min(vuoto.0), testo.1.max(vuoto.1))
    }

    /// Le righe che si vedono, anche in parte.
    pub fn righe_scoperte(&self) -> Range<usize> {
        let v = self.visible_rect();
        let prima = self.line_at_y(v.y()).0.line().max(0) as usize;
        prima..self.line_at_y(v.y() + v.height()).0.line().max(0) as usize + 1
    }

    /// Le stesse, con un po' di margine per scorrere.
    pub fn righe_in_vista(&self) -> Range<usize> {
        const MARGINE: usize = 60;
        let r = self.righe_scoperte();
        r.start.saturating_sub(MARGINE)..(r.end + MARGINE).min(self.buffer().line_count() as usize)
    }

    /// I colori del codice nelle righe `quali`; quelle senza tratti tornano normali.
    pub fn colora(&self, quali: Range<usize>, tratti: &[Tratti]) {
        let b = self.buffer();
        let (da, a) = (self.inizio_riga(quali.start), self.inizio_riga(quali.end));
        // Lo sfondo è scuro se il testo è chiaro.
        let c = self.color();
        let scuro = c.red() + c.green() + c.blue() > 1.5;
        for g in Genere::TUTTI {
            let nome = nome_di(g);
            b.remove_tag_by_name(&nome, &da, &a);
            if let Some(tag) = b.tag_table().lookup(&nome) {
                let [r, v, b] = g.colore(scuro).map(|x| x as f32 / 255.0);
                let colore = gdk::RGBA::new(r, v, b, 1.0);
                if tag.foreground_rgba() != Some(colore) {
                    tag.set_foreground_rgba(Some(&colore));
                }
            }
        }
        for n in quali {
            for (dove, g) in tratti.get(n).into_iter().flatten() {
                if let (Some(da), Some(a)) = (
                    b.iter_at_line_index(n as i32, dove.start as i32),
                    b.iter_at_line_index(n as i32, dove.end as i32),
                ) {
                    b.apply_tag_by_name(&nome_di(*g), &da, &a);
                }
            }
        }
    }

    pub fn scegli(&self, corrente: Option<usize>) {
        self.imp().corrente.set(corrente);
        self.queue_draw();
    }

    /// Le differenze nuove: rifà i vuoti e le parole colorate.
    pub fn mostra(&self, fasce: Vec<Fascia>, parole: &[(usize, Vec<Range<usize>>)]) {
        let alta = self.create_pango_layout(Some("Xg")).pixel_size().1;
        self.imp().alta.set(alta);
        let b = self.buffer();
        let tabella = b.tag_table();
        // Le etichette dei vuoti si rifanno ogni volta: le misure cambiano.
        let mut vecchie = Vec::new();
        tabella.foreach(|t| {
            if t.name().is_none() {
                vecchie.push(t.clone());
            }
        });
        for t in vecchie {
            tabella.remove(&t);
        }
        b.remove_tag_by_name("parola", &b.start_iter(), &b.end_iter());
        let mut sopra = 0;
        for f in fasce.iter().filter(|f| f.vuote > 0) {
            let vuoto = f.vuote as i32 * alta;
            if f.righe.end == 0 {
                sopra = vuoto;
                continue;
            }
            let tag = gtk::TextTag::builder().pixels_below_lines(vuoto).build();
            tabella.add(&tag);
            let da = self.inizio_riga(f.righe.end - 1);
            b.apply_tag(&tag, &da, &self.inizio_riga(f.righe.end));
        }
        self.set_top_margin(sopra);
        for (riga, parti) in parole {
            for p in parti {
                if let (Some(da), Some(a)) = (
                    b.iter_at_line_index(*riga as i32, p.start as i32),
                    b.iter_at_line_index(*riga as i32, p.end as i32),
                ) {
                    b.apply_tag_by_name("parola", &da, &a);
                }
            }
        }
        *self.imp().fasce.borrow_mut() = fasce;
        self.queue_draw();
    }
}
