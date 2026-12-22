//! « Lancer avec Windows » : clé `Run` de l'utilisateur.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::PCWSTR;

use crate::large;

/// Argument donné par Windows à l'ouverture de session.
pub const ARGUMENT: &str = "--demarrage";

const CLE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Désactivation faite depuis le Gestionnaire des tâches ou les Paramètres.
const CLE_APPROBATION: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALEUR: &str = "Nostos";

fn commande() -> Option<String> {
    Some(format!("\"{}\" {ARGUMENT}", std::env::current_exe().ok()?.display()))
}

fn inscrit() -> Option<String> {
    let (cle, nom) = (large(CLE_RUN), large(VALEUR));
    let mut tampon = [0u16; 1024];
    let mut taille = size_of_val(&tampon) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(cle.as_ptr()),
            PCWSTR(nom.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(tampon.as_mut_ptr().cast()),
            Some(&mut taille),
        )
    };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&tampon[..taille as usize / 2]).trim_end_matches('\0').to_string())
}

fn desactive_par_windows() -> bool {
    let (cle, nom) = (large(CLE_APPROBATION), large(VALEUR));
    let mut tampon = [0u8; 64];
    let mut taille = tampon.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(cle.as_ptr()),
            PCWSTR(nom.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(tampon.as_mut_ptr().cast()),
            Some(&mut taille),
        )
    };
    r == ERROR_SUCCESS && tampon[0] & 1 == 1
}

pub fn actif() -> bool {
    inscrit().zip(commande()).is_some_and(|(i, c)| i.eq_ignore_ascii_case(&c)) && !desactive_par_windows()
}

pub fn regler(actif: bool) {
    let (cle, nom) = (large(CLE_RUN), large(VALEUR));
    unsafe {
        if actif {
            let Some(c) = commande() else { return };
            let c = large(&c);
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(cle.as_ptr()),
                PCWSTR(nom.as_ptr()),
                REG_SZ.0,
                Some(c.as_ptr().cast()),
                (c.len() * 2) as u32,
            );
            let approbation = large(CLE_APPROBATION);
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(approbation.as_ptr()), PCWSTR(nom.as_ptr()));
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(cle.as_ptr()), PCWSTR(nom.as_ptr()));
        }
    }
}
