//! Il carattere a larghezza fissa. windows-reactor non lo fa scegliere, ma i suoi controlli
//! seguono le risorse dell'applicazione come ogni programma WinUI: se ne aggiungono due, una per
//! i testi e una per i controlli. Le interfacce sono quelle del Windows App SDK, chiamate a mano
//! perché il crate `windows` non le ha.

use std::ffi::c_void;

use windows::core::{GUID, HRESULT, HSTRING, IInspectable, IUnknown, Interface, Result, RuntimeName, factory};

const RISORSE: &str = r#"<ResourceDictionary
    xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
    xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <FontFamily x:Key="ContentControlThemeFontFamily">Consolas</FontFamily>
  <Style TargetType="TextBlock"><Setter Property="FontFamily" Value="Consolas"/></Style>
</ResourceDictionary>"#;

struct Applicazione;
impl RuntimeName for Applicazione {
    const NAME: &'static str = "Microsoft.UI.Xaml.Application";
}
struct Lettore;
impl RuntimeName for Lettore {
    const NAME: &'static str = "Microsoft.UI.Xaml.Markup.XamlReader";
}

const APPLICAZIONE_STATICA: GUID = GUID::from_u128(0x4e0d09f5_4358_512c_a987_503b52848e95);
const LETTORE_STATICO: GUID = GUID::from_u128(0x82a4cd9e_435e_5aeb_8c4f_300cece45cae);
const DIZIONARIO: GUID = GUID::from_u128(0x1b690975_a710_5783_a6e1_15836f6186c2);

// I posti nelle tabelle: i primi sei sono di IInspectable.
const CURRENT: usize = 6;
const RESOURCES: usize = 6;
const LOAD: usize = 6;
const MERGED_DICTIONARIES: usize = 8;
const APPEND: usize = 13;

fn come(o: &impl Interface, iid: &GUID) -> Result<IUnknown> {
    let mut p: *mut c_void = std::ptr::null_mut();
    unsafe {
        o.query(iid, &mut p).ok()?;
        Ok(IUnknown::from_raw(p))
    }
}

/// Il metodo al posto `n` della tabella di `o`.
unsafe fn metodo(o: &IUnknown, n: usize) -> *const c_void {
    unsafe { *(*(o.as_raw() as *const *const *const c_void)).add(n) }
}

/// Chiama un metodo senza argomenti che restituisce un oggetto.
unsafe fn leggi(o: &IUnknown, n: usize) -> Result<IUnknown> {
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(metodo(o, n));
        let mut p = std::ptr::null_mut();
        f(o.as_raw(), &mut p).ok()?;
        if p.is_null() {
            return Err(windows::Win32::Foundation::E_POINTER.into());
        }
        Ok(IUnknown::from_raw(p))
    }
}

/// Da chiamare sul thread della finestra, prima che nasca il primo testo.
pub fn fisso() -> Result<()> {
    unsafe {
        let statica = come(&factory::<Applicazione, IInspectable>()?, &APPLICAZIONE_STATICA)?;
        let risorse = come(&leggi(&leggi(&statica, CURRENT)?, RESOURCES)?, &DIZIONARIO)?;
        let unite = leggi(&risorse, MERGED_DICTIONARIES)?;

        let lettore = come(&factory::<Lettore, IInspectable>()?, &LETTORE_STATICO)?;
        let load: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(metodo(&lettore, LOAD));
        let xaml = HSTRING::from(RISORSE);
        let mut p = std::ptr::null_mut();
        load(lettore.as_raw(), std::mem::transmute_copy(&xaml), &mut p).ok()?;
        if p.is_null() {
            return Err(windows::Win32::Foundation::E_POINTER.into());
        }
        let nuove = come(&IUnknown::from_raw(p), &DIZIONARIO)?;

        let append: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
            std::mem::transmute(metodo(&unite, APPEND));
        append(unite.as_raw(), nuove.as_raw()).ok()
    }
}
