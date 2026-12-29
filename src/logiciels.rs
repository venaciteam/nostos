//! Ce que la fenêtre de réglages propose pour une règle : les logiciels ouverts,
//! ou un fichier ou un dossier choisi à la main.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, MAX_PATH};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, PCWSTR, w};

use crate::affectations::chemin_du_programme;
use crate::audio::reprendre;
use crate::large;
use crate::regles::{Usage, nom_du_logiciel};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ouvert {
    pub nom: String,
    pub chemin: String,
    /// Se sert du son en ce moment.
    pub son: bool,
}

/// Noms déjà lus dans les fichiers, pour ne pas les rouvrir chaque seconde.
#[derive(Default)]
pub struct Noms(HashMap<String, String>);

impl Noms {
    pub fn nom(&mut self, chemin: &str) -> String {
        self.0.entry(chemin.to_string()).or_insert_with(|| nom_du_logiciel(chemin, description(chemin))).clone()
    }
}

/// Logiciels qui se servent du son, puis ceux qui ont une fenêtre.
pub fn ouverts(usages: &[Usage], noms: &mut Noms) -> Vec<Ouvert> {
    let windows = dossier_de_windows();
    let soi = std::env::current_exe().map(|e| e.display().to_string()).unwrap_or_default();
    let mut liste: Vec<Ouvert> = Vec::new();
    let mut ajouter = |chemin: String, son: bool| {
        let connu = liste.iter().any(|o| o.chemin.eq_ignore_ascii_case(&chemin));
        // Les programmes de Windows n'ont d'intérêt que s'ils font du son.
        let de_windows = !son && chemin.to_lowercase().starts_with(&windows);
        if !connu && !de_windows && !chemin.eq_ignore_ascii_case(&soi) {
            liste.push(Ouvert { nom: noms.nom(&chemin), chemin, son });
        }
    };
    usages.iter().for_each(|u| ajouter(u.chemin.clone(), true));
    numeros_avec_fenetre().into_iter().filter_map(chemin_du_programme).for_each(|c| ajouter(c, false));
    liste.sort_by_key(|o| (!o.son, o.nom.to_lowercase()));
    liste
}

fn dossier_de_windows() -> String {
    let mut tampon = [0u16; MAX_PATH as usize];
    let n = unsafe { GetWindowsDirectoryW(Some(&mut tampon)) } as usize;
    format!("{}\\", String::from_utf16_lossy(&tampon[..n.min(tampon.len())])).to_lowercase()
}

fn numeros_avec_fenetre() -> Vec<u32> {
    unsafe extern "system" fn voir(fenetre: HWND, liste: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(fenetre).as_bool() && GetWindowTextLengthW(fenetre) > 0 {
                let liste = &mut *(liste.0 as *mut Vec<u32>);
                let mut numero = 0;
                GetWindowThreadProcessId(fenetre, Some(&mut numero));
                if numero != 0 && !liste.contains(&numero) {
                    liste.push(numero);
                }
            }
        }
        true.into()
    }
    let mut liste: Vec<u32> = Vec::new();
    let _ = unsafe { EnumWindows(Some(voir), LPARAM(&mut liste as *mut _ as isize)) };
    liste
}

/// « Description du fichier » de Propriétés > Détails.
fn description(chemin: &str) -> Option<String> {
    let chemin = large(chemin);
    unsafe {
        let taille = GetFileVersionInfoSizeW(PCWSTR(chemin.as_ptr()), None);
        if taille == 0 {
            return None;
        }
        let mut infos = vec![0u8; taille as usize];
        GetFileVersionInfoW(PCWSTR(chemin.as_ptr()), None, taille, infos.as_mut_ptr().cast()).ok()?;
        let lire = |question: &str| -> Option<(*const c_void, u32)> {
            let question = large(question);
            let (mut debut, mut n) = (std::ptr::null_mut(), 0);
            let lu = VerQueryValueW(infos.as_ptr().cast(), PCWSTR(question.as_ptr()), &mut debut, &mut n);
            (lu.as_bool() && !debut.is_null() && n != 0).then_some((debut as *const c_void, n))
        };
        let (langues, n) = lire(r"\VarFileInfo\Translation")?;
        if n < 4 {
            return None;
        }
        let langue = std::slice::from_raw_parts(langues.cast::<u16>(), 2);
        let (texte, n) = lire(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", langue[0], langue[1]))?;
        let texte = String::from_utf16_lossy(std::slice::from_raw_parts(texte.cast::<u16>(), n as usize));
        Some(texte.trim_end_matches('\0').to_string())
    }
}

/// Fenêtre de choix de Windows, sur son propre fil : les réglages restent
/// vivants pendant ce temps. `suite` reçoit le chemin choisi, sur ce fil.
pub fn demander(dossier: bool, parent: PCWSTR, suite: impl FnOnce(String) + Send + 'static) {
    let parent = unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, parent) }.map(|f| f.0 as isize).unwrap_or(0);
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let choisi = choisir(dossier, HWND(parent as *mut c_void));
        unsafe { CoUninitialize() };
        if let Ok(chemin) = choisi {
            suite(chemin);
        }
    });
}

fn choisir(dossier: bool, parent: HWND) -> windows::core::Result<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        let options = d.GetOptions()? | FOS_FORCEFILESYSTEM;
        if dossier {
            d.SetOptions(options | FOS_PICKFOLDERS)?;
            d.SetTitle(w!("Choisir un dossier"))?;
        } else {
            d.SetOptions(options)?;
            d.SetTitle(w!("Choisir un logiciel"))?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Logiciels"), pszSpec: w!("*.exe") }])?;
        }
        d.Show((!parent.is_invalid()).then_some(parent))?;
        Ok(reprendre(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?))
    }
}
