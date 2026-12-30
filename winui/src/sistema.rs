//! Quello che windows-reactor non offre e chiediamo direttamente a Windows: i tasti, la
//! rotella, i file trascinati, la domanda alla chiusura, il Cestino, le date.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::SystemTime;

use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F2, VK_F5, VK_F8, VK_HOME, VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, FO_DELETE, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_WANTNUKEWARNING, HDROP, SHFILEOPSTRUCTW,
    SHFileOperationW, SHQUERYRBINFO, SHQueryRecycleBinW, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumChildWindows, EnumThreadWindows, GetForegroundWindow, GetWindowRect,
    IsWindowVisible, MB_OK, MSG, MSLLHOOKSTRUCT, MessageBoxW, PM_REMOVE, PostMessageW,
    SetWindowsHookExW, WH_GETMESSAGE, WH_MOUSE_LL,
    WM_ACTIVATE, WM_CLOSE, WM_DROPFILES, WM_KEYDOWN, WM_MOUSEWHEEL, WM_NULL, WM_SYSKEYDOWN,
};
use windows::core::{BOOL, HSTRING, PCWSTR};

#[derive(Clone, Debug, PartialEq)]
pub enum Comando {
    /// Gli scatti (120 l'uno, meno con i touchpad), e se c'è Maiusc: allora si va di lato.
    Rotella(i32, bool),
    Su,
    Giu,
    PaginaSu,
    PaginaGiu,
    Inizio,
    Fine,
    Sinistra,
    Destra,
    Invio,
    Esci,
    Modifica,
    Togli,
    Aggiungi,
    TuttoScelto,
    Successiva,
    Precedente,
    CopiaDx,
    CopiaSx,
    Annulla,
    Ripeti,
    Salva,
    Ricarica,
    Nuovo,
    Rilasciati(Vec<PathBuf>),
    /// Si vuole chiudere la finestra, ma c'è qualcosa da salvare.
    Chiudi,
    /// La finestra è tornata davanti.
    Attivata,
}

/// Che cosa si sta facendo: decide quali tasti sono nostri e quali di WinUI.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Modo {
    /// La pagina iniziale: i tasti servono ai campi.
    Campi,
    /// Le righe di un confronto.
    Righe,
    /// Si scrive in una riga.
    Scrivo,
    /// C'è una domanda aperta: risponde WinUI.
    Domanda,
}

static MODO: AtomicU8 = AtomicU8::new(Modo::Campi as u8);
static DA_SALVARE: AtomicBool = AtomicBool::new(false);
static INVIA: OnceLock<Mutex<mpsc::Sender<Comando>>> = OnceLock::new();

pub fn stato(modo: Modo, da_salvare: bool) {
    MODO.store(modo as u8, Ordering::Relaxed);
    DA_SALVARE.store(da_salvare, Ordering::Relaxed);
}

fn invia(c: Comando) {
    if let Some(tx) = INVIA.get() {
        let _ = tx.lock().map(|tx| tx.send(c));
    }
}

/// Ctrl e Maiusc premuti in questo momento.
pub fn ctrl_maiusc() -> (bool, bool) {
    unsafe { (GetAsyncKeyState(VK_CONTROL.0 as i32) < 0, GetAsyncKeyState(VK_SHIFT.0 as i32) < 0) }
}

/// La finestra principale di questo thread (quella visibile).
pub fn finestra() -> Option<HWND> {
    unsafe extern "system" fn una(h: HWND, trovata: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                *(trovata.0 as *mut Option<HWND>) = Some(h);
                return false.into();
            }
        }
        true.into()
    }
    let mut trovata: Option<HWND> = None;
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(una),
            LPARAM(&mut trovata as *mut _ as isize),
        );
    }
    trovata
}

/// Quando la finestra c'è: i file trascinati (anche se il programma gira come amministratore,
/// dove WinUI non li riceve) e la domanda prima di chiudere.
pub fn aggancia() {
    unsafe extern "system" fn figlia(h: HWND, _: LPARAM) -> BOOL {
        unsafe { DragAcceptFiles(h, true) };
        true.into()
    }
    let Some(h) = finestra() else { return };
    unsafe {
        DragAcceptFiles(h, true);
        let _ = EnumChildWindows(Some(h), Some(figlia), LPARAM(0));
        let _ = SetWindowSubclass(h, Some(guardiano), 1, 0);
    }
}

/// Chiude la finestra; prima va detto con `stato` che non c'è più niente da salvare.
pub fn chiudi() {
    if let Some(h) = finestra() {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn guardiano(
    h: HWND,
    messaggio: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match messaggio {
        WM_CLOSE if DA_SALVARE.load(Ordering::Relaxed) => {
            invia(Comando::Chiudi);
            return LRESULT(0);
        }
        WM_ACTIVATE if w.0 & 0xFFFF != 0 => invia(Comando::Attivata),
        _ => {}
    }
    unsafe { DefSubclassProc(h, messaggio, w, l) }
}

/// Va chiamata sul thread della finestra; i comandi arrivano dal canale.
pub fn ascolta() -> mpsc::Receiver<Comando> {
    let (tx, rx) = mpsc::channel();
    let _ = INVIA.set(Mutex::new(tx));
    unsafe {
        let _ = SetWindowsHookExW(WH_GETMESSAGE, Some(gancio), None, GetCurrentThreadId());
        if let Ok(modulo) = GetModuleHandleW(None) {
            let _ = SetWindowsHookExW(WH_MOUSE_LL, Some(rotella), Some(modulo.into()), 0);
        }
    }
    rx
}

fn comando(m: &MSG) -> Option<Comando> {
    let premuto = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let (ctrl, alt, maiusc) = (premuto(VK_CONTROL), premuto(VK_MENU), premuto(VK_SHIFT));
    let modo = MODO.load(Ordering::Relaxed);
    let righe = modo == Modo::Righe as u8;
    let scrivo = modo == Modo::Scrivo as u8;
    if modo == Modo::Domanda as u8 {
        return None;
    }
    let tasto = VIRTUAL_KEY(m.wParam.0 as u16);
    // AltGr arriva come Ctrl+Alt: serve a scrivere, non è un comando.
    if alt && !ctrl && (righe || scrivo) {
        return match tasto {
            VK_DOWN => Some(Comando::Successiva),
            VK_UP => Some(Comando::Precedente),
            VK_RIGHT => Some(Comando::CopiaDx),
            VK_LEFT => Some(Comando::CopiaSx),
            _ => None,
        };
    }
    if alt {
        return None;
    }
    if ctrl {
        return match tasto.0 {
            0x4E => Some(Comando::Nuovo),
            0x53 if righe || scrivo => Some(Comando::Salva),
            0x5A if righe && maiusc => Some(Comando::Ripeti),
            0x5A if righe => Some(Comando::Annulla),
            0x59 if righe => Some(Comando::Ripeti),
            0x41 if righe => Some(Comando::TuttoScelto),
            _ if righe && tasto == VK_HOME => Some(Comando::Inizio),
            _ if righe && tasto == VK_END => Some(Comando::Fine),
            _ => None,
        };
    }
    match tasto {
        VK_F5 => Some(Comando::Ricarica),
        VK_F8 if righe || scrivo => {
            Some(if maiusc { Comando::Precedente } else { Comando::Successiva })
        }
        VK_RETURN if righe || scrivo => Some(Comando::Invio),
        VK_ESCAPE if scrivo => Some(Comando::Esci),
        VK_F2 if righe => Some(Comando::Modifica),
        VK_DELETE if righe => Some(Comando::Togli),
        VK_INSERT if righe => Some(Comando::Aggiungi),
        VK_UP if righe => Some(Comando::Su),
        VK_DOWN if righe => Some(Comando::Giu),
        VK_PRIOR if righe => Some(Comando::PaginaSu),
        VK_NEXT if righe => Some(Comando::PaginaGiu),
        VK_HOME if righe => Some(Comando::Inizio),
        VK_END if righe => Some(Comando::Fine),
        VK_LEFT if righe => Some(Comando::Sinistra),
        VK_RIGHT if righe => Some(Comando::Destra),
        _ => None,
    }
}

unsafe extern "system" fn gancio(codice: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if codice >= 0 && wparam.0 == PM_REMOVE.0 as usize {
            let messaggio = &mut *(lparam.0 as *mut MSG);
            match messaggio.message {
                WM_DROPFILES => {
                    // Lo gestiamo noi e lo togliamo alla finestra, che libererebbe il rilascio una seconda volta.
                    let file = rilasciati(HDROP(messaggio.wParam.0 as *mut _));
                    messaggio.message = WM_NULL;
                    invia(Comando::Rilasciati(file));
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if let Some(c) = comando(messaggio) {
                        // Un tasto nostro non deve anche premere il pulsante che ha il fuoco.
                        messaggio.message = WM_NULL;
                        invia(c);
                    }
                }
                _ => {}
            }
        }
        CallNextHookEx(None, codice, wparam, lparam)
    }
}

/// I file rilasciati; libera la memoria del rilascio.
unsafe fn rilasciati(rilascio: HDROP) -> Vec<PathBuf> {
    unsafe {
        let quanti = DragQueryFileW(rilascio, u32::MAX, None);
        let file = (0..quanti)
            .map(|i| {
                let mut nome = vec![0u16; DragQueryFileW(rilascio, i, None) as usize + 1];
                let n = DragQueryFileW(rilascio, i, Some(&mut nome)) as usize;
                PathBuf::from(String::from_utf16_lossy(&nome[..n]))
            })
            .collect();
        DragFinish(rilascio);
        file
    }
}

/// WinUI riceve la rotella per una strada che `gancio` non vede: la prendiamo prima, solo con la
/// nostra finestra davanti e il puntatore sopra. Le righe le facciamo scorrere noi.
unsafe extern "system" fn rotella(codice: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let modo = MODO.load(Ordering::Relaxed);
        if codice >= 0
            && wparam.0 == WM_MOUSEWHEEL as usize
            && (modo == Modo::Righe as u8 || modo == Modo::Scrivo as u8)
            && let Some(h) = finestra()
            && GetForegroundWindow() == h
        {
            let m = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let mut r = RECT::default();
            let dentro = GetWindowRect(h, &mut r).is_ok()
                && (r.left..r.right).contains(&m.pt.x)
                && (r.top..r.bottom).contains(&m.pt.y);
            if dentro {
                let scatto = (m.mouseData >> 16) as u16 as i16 as i32;
                invia(Comando::Rotella(scatto, ctrl_maiusc().1));
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, codice, wparam, lparam)
    }
}

fn larga(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Mette un file nel Cestino. `false` se non si può: chi chiama allora chiede che fare.
///
/// Dove il Cestino non c'è Windows cancellerebbe per sempre senza dirlo, perciò prima si
/// guarda: solo dischi interni, e solo se il Cestino risponde. Per un file troppo grande per
/// il Cestino è Windows stesso a chiedere (`FOF_WANTNUKEWARNING`).
pub fn cestina(file: &Path) -> bool {
    const DISCO_FISSO: u32 = 3;
    let nome = larga(file);
    let mut radice = vec![0u16; nome.len() + 4];
    unsafe {
        if GetVolumePathNameW(PCWSTR(nome.as_ptr()), &mut radice).is_err() {
            return false;
        }
        let r = PCWSTR(radice.as_ptr());
        let mut info =
            SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        if GetDriveTypeW(r) != DISCO_FISSO || SHQueryRecycleBinW(r, &mut info).is_err() {
            return false;
        }
        // La lista dei nomi finisce con due zeri.
        let mut lista = nome;
        lista.push(0);
        let mut fai = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(lista.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_WANTNUKEWARNING).0
                as u16,
            ..Default::default()
        };
        SHFileOperationW(&mut fai) == 0 && !fai.fAnyOperationsAborted.as_bool() && !file.exists()
    }
}

/// Data e ora locali, scritte come vuole Windows.
pub fn data(d: SystemTime) -> Option<String> {
    let dal_1970 = d.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let scatti = (dal_1970 + 11_644_473_600) * 10_000_000;
    let file =
        FILETIME { dwLowDateTime: scatti as u32, dwHighDateTime: (scatti >> 32) as u32 };
    let (mut utc, mut qui) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut testo = [0u16; 64];
    let n = unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut qui).ok()?;
        GetDateFormatEx(None, DATE_SHORTDATE, Some(&qui), None, Some(&mut testo), None)
    };
    (n > 1).then(|| {
        let giorno = String::from_utf16_lossy(&testo[..n as usize - 1]);
        format!("{giorno} {:02}:{:02}", qui.wHour, qui.wMinute)
    })
}

/// Un programma con la finestra parte senza terminale: si usa quello da cui è stato lanciato.
/// Se non ce n'è uno (un collegamento, Esegui), il testo va in un messaggio.
pub fn scrivi_nel_terminale(testo: &str, errore: bool) {
    use std::io::Write;
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };

    let quale = if errore { STD_ERROR_HANDLE } else { STD_OUTPUT_HANDLE };
    // Con `| more` o `> file` l'uscita c'è già.
    let gia = unsafe { GetStdHandle(quale) }.is_ok_and(|h| !h.is_invalid());
    let pronta = gia
        || unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_ok()
            && std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$").is_ok_and(|f| {
                // Il terminale resta aperto fino alla fine del programma.
                unsafe { SetStdHandle(quale, HANDLE(f.into_raw_handle())) }.is_ok()
            });
    // La shell non aspetta i programmi con la finestra e ha già scritto il suo invito: si va a capo.
    let capo = if gia { "" } else { "\n" };
    let testo = format!("{capo}{testo}");
    if pronta {
        // Se chi legge ha già chiuso (`| more`) non è un errore.
        let _ = if errore {
            std::io::stderr().write_all(testo.as_bytes())
        } else {
            std::io::stdout().write_all(testo.as_bytes())
        };
        return;
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(testo.trim()), &HSTRING::from("Riscontro"), MB_OK);
    }
}
