//! Nostos : remet les entrées et sorties audio par défaut de Windows, au
//! démarrage et quand un appareil est rebranché.
//!
//! Options :
//! - `--reglages` : la fenêtre de réglages (lancée par l'icône) ;
//! - `--etat` : ce que Windows annonce et ce que veut le profil, sans rien changer ;
//! - `--essai-a-blanc` : l'icône tourne, note ses décisions dans le journal et
//!   ne change rien.

#![windows_subsystem = "windows"]

#[allow(non_snake_case)]
mod affectations;
mod appli;
#[allow(non_snake_case)]
mod audio;
mod demarrage;
mod diffusion;
mod fenetre;
mod journal;
mod logiciels;
mod maj;
mod moteur;
mod notification;
mod profils;
mod regles;
mod textes;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::core::w;

/// Tout est décidé et noté dans le journal, rien n'est changé dans Windows.
pub const A_BLANC: &str = "--essai-a-blanc";

/// Texte terminé par un zéro, pour les fonctions Windows.
pub fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain(std::iter::once(0)).collect()
}

fn ouvrir_com(mode: COINIT) {
    let _ = unsafe { CoInitializeEx(None, mode) };
}

fn main() {
    std::panic::set_hook(Box::new(|infos| journal::noter(format!("arrêt inattendu : {infos}"))));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let demande = |a: &str| args.iter().any(|x| x == a);
    let reglages = demande(fenetre::ARGUMENT);

    // Installation, désinstallation et mises à jour : passe en premier, et peut
    // terminer le programme.
    let mut relance_par_maj = false;
    velopack::VelopackApp::build()
        // La fenêtre de réglages n'installe rien : l'icône, elle, est ouverte.
        .set_auto_apply_on_startup(!reglages)
        .on_after_install_fast_callback(|_| demarrage::regler(true))
        .on_before_uninstall_fast_callback(|_| {
            demarrage::regler(false);
            notification::desinscrire();
            appli::rendre_les_logiciels();
        })
        .on_restarted(|_| relance_par_maj = true)
        .run();

    if reglages {
        ouvrir_com(COINIT_APARTMENTTHREADED);
        fenetre::lancer();
        return;
    }
    // Sans attente de messages pendant les appels : Windows ne peut pas rappeler
    // l'icône au milieu d'un réglage.
    ouvrir_com(COINIT_MULTITHREADED);
    if demande("--etat") {
        etat();
        return;
    }

    // Une seule icône : un second lancement ouvre les réglages.
    let _verrou = unsafe { CreateMutexW(None, true, w!("Local\\Nostos.Icone")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !demande(demarrage::ARGUMENT) {
            appli::demander_les_reglages();
        }
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    appli::lancer(appli::Lancement {
        ouverture_de_session: demande(demarrage::ARGUMENT),
        apres_maj: relance_par_maj || demande(maj::ARGUMENT),
        a_blanc: demande(A_BLANC),
    });
}

fn etat() {
    unsafe {
        // Programme « fenêtré », sans console à lui.
        if GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| h.is_invalid() || h.0.is_null()) {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let reglages = match profils::Reglages::lire() {
        profils::Lecture::Lus(r) => r,
        _ => Default::default(),
    };
    let audio = match audio::Audio::ouvrir() {
        Ok(a) => a,
        Err(e) => return println!("audio indisponible : {e}"),
    };
    let vue = match audio.vue() {
        Ok(v) => v,
        Err(e) => return println!("audio indisponible : {e}"),
    };
    print!("{}", appli::decrire(&vue, &reglages));
    // Qui se sert de chaque appareil : c'est là que se voit une diffusion à distance.
    println!("En cours d'utilisation");
    for a in vue.sorties.iter().chain(&vue.entrees) {
        let programmes = audio.utilisateurs(&a.id).unwrap_or_default();
        if programmes.is_empty() {
            continue;
        }
        let noms: Vec<_> =
            programmes.iter().map(|p| if p.nom.is_empty() { format!("programme {}", p.numero) } else { p.nom.clone() }).collect();
        let genre = if audio.virtuel(&a.id) { " (virtuel)" } else { "" };
        println!("    {}{genre} : {}", a.nom, noms.join(", "));
    }
    print!("{}", appli::decrire_regles(&audio, &vue, &reglages));
    let laissees = appli::places_laissees(&audio, &vue, &reglages);
    if !laissees.is_empty() {
        println!("Laissé à un autre logiciel");
        for place in laissees {
            println!("    {}", textes::place(place));
        }
    }
}
