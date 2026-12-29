//! L'icône près de l'horloge : son menu, ses messages, et la surveillance de
//! l'audio. Rien ne tourne en boucle : Nostos dort jusqu'à ce que Windows le
//! prévienne d'un changement.

use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_LARGE_ICON, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME,
    NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW,
    FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, HMENU, IMAGE_ICON, KillTimer, LR_DEFAULTCOLOR, LoadImageW,
    MENU_ITEM_FLAGS, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PBT_APMRESUMEAUTOMATIC, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXICON, SM_CXSMICON, SM_REMOTESESSION, SYSTEM_METRICS_INDEX,
    SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_NULL,
    WM_POWERBROADCAST, WM_TIMER, WNDCLASSW,
};
use windows::core::{PCSTR, PCWSTR, w};

use crate::affectations::{self, Oreilles};
use crate::audio::{self, Audio, Nouvelle, Refus};
use crate::diffusion::{self, Avis, Constat, Diffusion, Programme, Regard};
use crate::journal::noter;
use crate::maj::{self, Resultat};
use crate::moteur::{GardeFou, Moteur, Motif, Vue, trouver};
use crate::profils::{self, Lecture, Place, Profil, Reglages};
use crate::regles::{self, Affectations, Geste, Sens};
use crate::textes::{self, Message};
use crate::{demarrage, large, notification};

const CLASSE: PCWSTR = w!("Nostos.Icone");

const MSG_ICONE: u32 = WM_APP + 1;
const MSG_AUDIO: u32 = WM_APP + 2;
const MSG_MAJ: u32 = WM_APP + 3;
/// Envoyé par la fenêtre de réglages après un changement.
const MSG_RELIRE: u32 = WM_APP + 4;
/// Envoyé par un second lancement de Nostos : ouvrir les réglages.
const MSG_OUVRIR: u32 = WM_APP + 5;
const MSG_REMETTRE_ICONE: u32 = WM_APP + 6;
const MSG_MESSAGE_PERDU: u32 = WM_APP + 7;
/// Un programme commence à se servir du son.
const MSG_SON: u32 = WM_APP + 8;

/// Icône choisie au clavier (`NIN_SELECT | NINF_KEY`).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const MIN_EXAMEN: usize = 1;
const MIN_ABSENTS: usize = 2;
const MIN_MAJ: usize = 3;
const MIN_AUDIO: usize = 4;
const MIN_TEMOIN: usize = 5;
const MIN_DIFFUSION: usize = 6;
const MIN_REGLES: usize = 7;

/// Attente après la dernière nouvelle de Windows : un appareil branché en
/// envoie plusieurs d'affilée.
const REPOS: Duration = Duration::from_millis(600);
/// Au-delà, l'examen a lieu même si les nouvelles continuent.
const REPOS_MAX: Duration = Duration::from_millis(2500);
/// Un changement d'appareil par défaut qui suit un branchement d'aussi près
/// vient de Windows, pas de la personne.
const GRACE: Duration = Duration::from_secs(3);
/// À l'ouverture de session, les appareils arrivent en désordre : tout
/// changement est attribué à Windows pendant ce temps.
const OUVERTURE: Duration = Duration::from_secs(60);
/// Délai avant de signaler un appareil absent. À l'ouverture de session, les
/// appareils USB mettent du temps à arriver ; ensuite, il suffit de laisser
/// passer une coupure d'un instant.
const ABSENTS_OUVERTURE: Duration = Duration::from_secs(20);
const ABSENTS: Duration = Duration::from_millis(1500);
const PREMIERE_MAJ: Duration = Duration::from_secs(90);
const RYTHME_MAJ: Duration = Duration::from_secs(12 * 3600);
/// Fenêtre de réglages ouverte au moment d'installer : nouvel essai plus tard.
const MAJ_REPORTEE: Duration = Duration::from_secs(600);
/// Au-delà, le démarrage est considéré comme réussi.
const TEMOIN: Duration = Duration::from_secs(15);
const NOUVEL_ESSAI_AUDIO: Duration = Duration::from_secs(10);
const ESSAIS_AUDIO: u32 = 30;
/// Session ouverte par le bureau à distance : prochain coup d'œil.
const BUREAU_A_DISTANCE: Duration = Duration::from_secs(5);
/// Un programme qui s'ouvre crée souvent plusieurs sons d'affilée. Court : plus la règle
/// arrive tôt, moins le son se fait entendre ailleurs.
const REPOS_REGLES: Duration = Duration::from_millis(150);
/// Windows refuse un programme dont le son n'est pas encore prêt : nouveaux essais.
const NOUVEL_ESSAI_REGLES: Duration = Duration::from_secs(1);
const ESSAIS_REGLES: u32 = 5;
const ENTRE_DEUX_ANNULATIONS: Duration = Duration::from_secs(30);

const CMD_REMETTRE: usize = 1;
const CMD_FORCE: usize = 2;
const CMD_REGLAGES: usize = 3;
const CMD_DEMARRAGE: usize = 4;
const CMD_MAJ: usize = 5;
const CMD_QUITTER: usize = 6;
const CMD_PROFIL: usize = 100;

/// Façon dont Nostos a été lancé.
#[derive(Clone, Copy, Default)]
pub struct Lancement {
    pub ouverture_de_session: bool,
    pub apres_maj: bool,
    /// Tout est décidé et noté, rien n'est changé dans Windows.
    pub a_blanc: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aspect {
    Normal,
    Attente,
    Force,
}

struct Etat {
    fenetre: HWND,
    lancement: Lancement,
    lance_a: Instant,
    reglages: Reglages,
    audio: Option<Audio>,
    essais_audio: u32,
    moteur: Moteur,
    garde_fou: GardeFou,
    diffusion: Diffusion,
    /// Ce que Nostos a demandé à Windows de garder pour des logiciels.
    affectations: Affectations,
    oreilles: Oreilles,
    garde_fou_regles: GardeFou,
    /// Règles à examiner bientôt, et pourquoi.
    regles_a_voir: Option<Motif>,
    essais_regles: u32,
    /// « Remettre le profil en place » : passe outre une diffusion en cours.
    passer_outre: bool,
    /// Motif du prochain examen, s'il est imposé.
    motif_impose: Option<Motif>,
    premiere_nouvelle: Option<Instant>,
    dernier_branchement: Option<Instant>,
    branchement_a_voir: bool,
    absents: Vec<Place>,
    absents_signales: Vec<Place>,
    derniere_annulation: Option<Instant>,
    refus_signale: bool,
    /// Le lancement précédent s'est arrêté net : la mise à jour passe avant l'audio.
    prudent: bool,
    recherche_en_cours: bool,
    recherche_demandee: bool,
    maj: Option<Box<velopack::UpdateInfo>>,
    maj_prete: bool,
    icone: HICON,
    /// Image des messages de secours.
    image: HICON,
    dernier_message: Option<Message>,
    aspect: Option<Aspect>,
    bulle: String,
    message_barre: u32,
}

thread_local! {
    static ETAT: RefCell<Option<Etat>> = const { RefCell::new(None) };
}

/// Accès à l'état. Sans effet s'il est déjà tenu : Windows peut rappeler la
/// fenêtre pendant un appel en cours.
fn avec_etat<R>(f: impl FnOnce(&mut Etat) -> R) -> Option<R> {
    ETAT.with(|e| e.try_borrow_mut().ok()?.as_mut().map(f))
}

fn fenetre_ouverte() -> Option<HWND> {
    unsafe { FindWindowW(CLASSE, None).ok() }.filter(|f| !f.is_invalid())
}

/// Prévient l'icône que les réglages ont changé (depuis la fenêtre de réglages).
pub fn prevenir_reglages_changes() {
    if let Some(f) = fenetre_ouverte() {
        let _ = unsafe { PostMessageW(Some(f), MSG_RELIRE, WPARAM(0), LPARAM(0)) };
    }
}

/// Demande à la copie déjà ouverte d'afficher les réglages.
pub fn demander_les_reglages() {
    if let Some(f) = fenetre_ouverte() {
        let _ = unsafe { PostMessageW(Some(f), MSG_OUVRIR, WPARAM(0), LPARAM(0)) };
    }
}

fn poster(fenetre: isize, message: u32, valeur: usize) {
    let _ = unsafe { PostMessageW(Some(HWND(fenetre as *mut _)), message, WPARAM(valeur), LPARAM(0)) };
}

fn minuterie(e: &Etat, id: usize, delai: Duration) {
    unsafe { SetTimer(Some(e.fenetre), id, delai.as_millis() as u32, None) };
}

fn arreter(e: &Etat, id: usize) {
    let _ = unsafe { KillTimer(Some(e.fenetre), id) };
}

/// Présent tant que le démarrage n'a pas réussi : s'il est là au lancement
/// suivant, Nostos s'est arrêté net la dernière fois.
fn temoin() -> PathBuf {
    profils::dossier().join("demarrage.en-cours")
}

pub fn lancer(lancement: Lancement) {
    menus_sombres();
    let (reglages, premier_lancement, illisibles) = match Reglages::lire() {
        Lecture::Lus(r) => (r, false, false),
        Lecture::Absents => (Reglages::default(), true, false),
        Lecture::Illisibles => {
            profils::mettre_de_cote();
            (Reglages::default(), false, true)
        }
    };
    let prudent = temoin().exists();
    let _ = std::fs::create_dir_all(profils::dossier());
    let _ = std::fs::write(temoin(), b"");
    notification::inscrire();
    noter(format!(
        "lancement de {}{}{}{}{}",
        textes::version(),
        if lancement.ouverture_de_session { ", ouverture de session" } else { "" },
        if lancement.apres_maj { ", après mise à jour" } else { "" },
        if lancement.a_blanc { ", à blanc" } else { "" },
        if prudent { ", prudent (arrêt net au lancement précédent)" } else { "" },
    ));

    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let classe =
            WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance, lpszClassName: CLASSE, ..Default::default() };
        RegisterClassW(&classe);
        // Fenêtre jamais affichée : elle reçoit les clics de l'icône et les nouvelles.
        let Ok(fenetre) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASSE,
            w!("Nostos"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        let message_barre = RegisterWindowMessageW(w!("TaskbarCreated"));
        ETAT.with(|e| {
            *e.borrow_mut() = Some(Etat {
                fenetre,
                lancement,
                lance_a: Instant::now(),
                reglages,
                audio: None,
                essais_audio: 0,
                moteur: Moteur::default(),
                garde_fou: GardeFou::default(),
                diffusion: Diffusion::default(),
                affectations: Affectations::lire(),
                oreilles: Oreilles::default(),
                garde_fou_regles: GardeFou::default(),
                regles_a_voir: None,
                essais_regles: 0,
                passer_outre: false,
                motif_impose: Some(if lancement.apres_maj { Motif::Reprise } else { Motif::Appliquer }),
                premiere_nouvelle: None,
                dernier_branchement: None,
                branchement_a_voir: false,
                absents: Vec::new(),
                absents_signales: Vec::new(),
                derniere_annulation: None,
                refus_signale: false,
                prudent,
                recherche_en_cours: false,
                recherche_demandee: false,
                maj: None,
                maj_prete: false,
                icone: HICON::default(),
                image: charger_icone(1, SM_CXICON),
                dernier_message: None,
                aspect: None,
                bulle: String::new(),
                message_barre,
            })
        });
        avec_etat(|e| {
            ajouter_icone(e);
            minuterie(e, MIN_TEMOIN, TEMOIN);
            if prudent {
                chercher_maj(e);
            } else {
                ouvrir_audio(e);
                minuterie(e, MIN_MAJ, PREMIERE_MAJ);
            }
            if lancement.apres_maj {
                notifier(e, textes::mis_a_jour());
            }
            if illisibles {
                notifier(e, textes::reglages_illisibles());
            }
        });
        if premier_lancement {
            ouvrir_reglages();
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Quelle que soit la façon de fermer : l'icône part, et l'écoute de l'audio
    // s'arrête.
    if let Some(e) = ETAT.with(|e| e.borrow_mut().take()) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &donnees_icone(&e));
            let _ = DestroyIcon(e.icone);
            let _ = DestroyIcon(e.image);
        }
    }
    let _ = std::fs::remove_file(temoin());
    noter("fermeture");
}

unsafe extern "system" fn procedure(fenetre: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            avec_etat(|e| minuterie_echue(e, wparam.0));
        }
        MSG_AUDIO => {
            avec_etat(|e| nouvelle_audio(e, wparam.0 == 1));
        }
        MSG_SON => {
            avec_etat(|e| {
                e.essais_regles = 0;
                prevoir_regles(e, Motif::Changement, REPOS_REGLES);
            });
        }
        MSG_ICONE => {
            if matches!((lparam.0 & 0xFFFF) as u32, NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU) {
                ouvrir_menu(fenetre);
            }
        }
        MSG_MESSAGE_PERDU => {
            avec_etat(|e| {
                noter("notification perdue par Windows");
                secourir_message(e);
            });
        }
        MSG_MAJ => {
            // La réponse voyage dans le message, sous forme de pointeur.
            let resultat = unsafe { Box::from_raw(wparam.0 as *mut Resultat) };
            avec_etat(|e| reponse_maj(e, *resultat));
        }
        MSG_RELIRE => {
            avec_etat(relire_reglages);
        }
        MSG_OUVRIR => ouvrir_reglages(),
        MSG_REMETTRE_ICONE => {
            avec_etat(ajouter_icone);
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            avec_etat(|e| nouvelle_audio(e, true));
        }
        WM_ENDSESSION if wparam.0 != 0 => {
            // Windows s'arrête : ce n'est pas un arrêt net.
            let _ = std::fs::remove_file(temoin());
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            // Explorateur relancé : l'icône est à remettre.
            if avec_etat(|e| msg != 0 && msg == e.message_barre) == Some(true) {
                poster(fenetre.0 as isize, MSG_REMETTRE_ICONE, 0);
            }
            return unsafe { DefWindowProcW(fenetre, msg, wparam, lparam) };
        }
    }
    LRESULT(if msg == WM_POWERBROADCAST { 1 } else { 0 })
}

fn minuterie_echue(e: &mut Etat, id: usize) {
    arreter(e, id);
    match id {
        MIN_EXAMEN => examiner(e),
        // Un examen déjà prévu suffira.
        MIN_DIFFUSION if e.premiere_nouvelle.is_none() => {
            e.motif_impose.get_or_insert(Motif::Branchement);
            examiner(e);
        }
        MIN_REGLES => examiner_regles(e),
        MIN_ABSENTS => signaler_absents(e),
        MIN_MAJ => {
            // Une version déjà rapatriée attend peut-être la fermeture des réglages.
            if e.maj_prete { installer_si_possible(e) } else { chercher_maj(e) }
        }
        MIN_AUDIO => ouvrir_audio(e),
        MIN_TEMOIN => {
            let _ = std::fs::remove_file(temoin());
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

fn ouvrir_audio(e: &mut Etat) {
    e.prudent = false;
    if e.audio.is_some() {
        return;
    }
    let adresse = e.fenetre.0 as isize;
    let ouvert = Audio::ouvrir().and_then(|mut a| {
        a.ecouter(move |n| poster(adresse, MSG_AUDIO, (n == Nouvelle::Appareils) as usize))?;
        Ok(a)
    });
    match ouvert {
        Ok(a) => {
            e.audio = Some(a);
            examiner(e);
        }
        Err(erreur) => {
            // Au démarrage de Windows, le service audio n'est pas toujours prêt.
            e.essais_audio += 1;
            if e.essais_audio == ESSAIS_AUDIO {
                noter(format!("audio indisponible : {erreur}"));
                notifier(e, textes::audio_indisponible());
            }
            let delai = if e.essais_audio < ESSAIS_AUDIO { NOUVEL_ESSAI_AUDIO } else { NOUVEL_ESSAI_AUDIO * 30 };
            minuterie(e, MIN_AUDIO, delai);
        }
    }
}

fn nouvelle_audio(e: &mut Etat, branchement: bool) {
    let maintenant = Instant::now();
    if branchement {
        e.dernier_branchement = Some(maintenant);
        e.branchement_a_voir = true;
    }
    let premiere = *e.premiere_nouvelle.get_or_insert(maintenant);
    let reste = (premiere + REPOS_MAX).saturating_duration_since(maintenant);
    minuterie(e, MIN_EXAMEN, REPOS.min(reste).max(Duration::from_millis(10)));
}

/// Motif d'un examen qui suit une nouvelle de Windows.
fn motif(e: &Etat, maintenant: Instant) -> Motif {
    let ouverture = e.lancement.ouverture_de_session && maintenant.duration_since(e.lance_a) < OUVERTURE;
    let recent = e.dernier_branchement.is_some_and(|t| {
        // Le changement date de la première nouvelle, pas de la fin de l'attente.
        e.premiere_nouvelle.unwrap_or(maintenant).saturating_duration_since(t) < GRACE
    });
    if ouverture || e.branchement_a_voir || recent { Motif::Branchement } else { Motif::Changement }
}

fn examiner(e: &mut Etat) {
    let maintenant = Instant::now();
    let motif = e.motif_impose.take().unwrap_or_else(|| motif(e, maintenant));
    e.premiere_nouvelle = None;
    e.branchement_a_voir = false;
    let Some(audio) = &e.audio else {
        // Rien n'a encore pu être appliqué : le motif reste dû.
        e.motif_impose = Some(motif);
        return;
    };
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        // Bureau à distance de Windows : la session a ses propres appareils, et ceux du PC ont
        // disparu. Tout est réexaminé au retour.
        let motif = if motif == Motif::Changement { Motif::Branchement } else { motif };
        e.motif_impose = Some(motif);
        arreter(e, MIN_ABSENTS);
        minuterie(e, MIN_DIFFUSION, BUREAU_A_DISTANCE);
        return;
    }
    let vue = match audio.vue() {
        Ok(v) => v,
        Err(erreur) => {
            noter(format!("lecture des appareils impossible : {erreur}"));
            e.motif_impose = Some(motif);
            minuterie(e, MIN_EXAMEN, NOUVEL_ESSAI_AUDIO);
            return;
        }
    };
    let Some(profil) = e.reglages.profil().cloned() else {
        e.absents.clear();
        examiner_regles_pour(e, motif, &vue);
        rafraichir(e);
        return;
    };

    let absents = Moteur::absents(&profil, &vue);
    let en_pause = e.garde_fou.en_pause(maintenant) && motif != Motif::Appliquer;
    if !en_pause {
        let passer_outre = std::mem::take(&mut e.passer_outre);
        let ouverture = e.lancement.ouverture_de_session && e.lance_a.elapsed() < OUVERTURE;
        let avis = suivre_diffusion(&mut e.diffusion, passer_outre, ouverture, audio, &profil, &vue, maintenant);
        let decision = e.moteur.examiner(&profil, &vue, motif, &avis);
        // Dit au journal si Windows avait déjà tout remis avant Nostos.
        for place in e.absents.iter().filter(|p| !absents.contains(p)) {
            let a_remettre = decision.actions.iter().any(|a| a.place == *place);
            let suite = if a_remettre { "à remettre" } else { "déjà en place" };
            noter(format!("de retour, {suite} : {}", textes::place(*place)));
        }
        for action in &decision.actions {
            let nom = nom_de(&vue, action.place, &action.id);
            let place = textes::place(action.place);
            if e.lancement.a_blanc {
                noter(format!("à blanc, {motif:?} : {place} → {nom}"));
                continue;
            }
            match audio.regler(action.place, &action.id) {
                Ok(()) => {
                    e.diffusion.remise(action.place, Instant::now());
                    noter(format!("{motif:?} : {place} → {nom}"));
                }
                Err(refus) => {
                    noter(format!("{motif:?} : {place} → {nom} : {refus}"));
                    if !e.refus_signale && !appareil_parti(audio, action.place, &action.id, refus) {
                        e.refus_signale = true;
                        notifier(e, textes::refus_de_windows());
                        chercher_maj(e);
                    }
                    break;
                }
            }
        }
        let bras_de_fer = !e.lancement.a_blanc
            && motif == Motif::Changement
            && !decision.actions.is_empty()
            && e.garde_fou.noter(maintenant);
        if bras_de_fer {
            noter("pause : un autre logiciel change sans cesse les appareils");
            notifier(e, textes::bras_de_fer());
        } else if let Some(place) = decision.annules.first()
            && e.derniere_annulation.is_none_or(|t| maintenant.duration_since(t) > ENTRE_DEUX_ANNULATIONS)
        {
            e.derniere_annulation = Some(maintenant);
            notifier(e, textes::changement_annule(*place, &profil.nom));
        }
    }

    match e.diffusion.prochain_examen() {
        Some(delai) => minuterie(e, MIN_DIFFUSION, delai),
        None => arreter(e, MIN_DIFFUSION),
    }
    suivre_absents(e, absents);
    examiner_regles_pour(e, motif, &vue);
    rafraichir(e);
}

// ---------------------------------------------------------------------------
// Règles par logiciel
// ---------------------------------------------------------------------------

fn prevoir_regles(e: &mut Etat, motif: Motif, delai: Duration) {
    // Un motif plus fort déjà prévu reste dû.
    if e.regles_a_voir.is_none_or(|m| m == Motif::Changement) {
        e.regles_a_voir = Some(motif);
    }
    minuterie(e, MIN_REGLES, delai);
}

fn examiner_regles(e: &mut Etat) {
    let motif = e.regles_a_voir.take().unwrap_or(Motif::Changement);
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        return;
    }
    let Some(vue) = e.audio.as_ref().and_then(|a| a.vue().ok()) else { return };
    examiner_regles_pour(e, motif, &vue);
}

fn examiner_regles_pour(e: &mut Etat, motif: Motif, vue: &Vue) {
    let Some(audio) = &e.audio else { return };
    let (nom, force, regles) =
        e.reglages.profil().map(|p| (p.nom.clone(), p.force, p.logiciels.clone())).unwrap_or_default();
    // Sans règle, il peut rester un réglage à retirer d'un logiciel encore fermé.
    if regles.is_empty() && e.affectations.est_vide() {
        e.oreilles.fermer();
        return;
    } else {
        let adresse = e.fenetre.0 as isize;
        e.oreilles.suivre(audio.enumerateur(), vue, move || poster(adresse, MSG_SON, 0));
    }
    let maintenant = Instant::now();
    // Après une mise à jour de Nostos, un choix fait à la main reste respecté.
    let motif = if motif == Motif::Reprise { Motif::Changement } else { motif };
    if e.garde_fou_regles.en_pause(maintenant) && motif != Motif::Appliquer {
        return;
    }
    let usages = affectations::usages(audio.enumerateur(), vue);
    let gestes = e.affectations.examiner(&regles, force, vue, &usages, motif);
    let avant = e.affectations.clone();
    let (mut pas_prets, mut refuse, mut annule, mut bras_de_fer) = (false, false, None, false);
    for geste in gestes {
        let quoi = decrire_geste(&geste, vue);
        if e.lancement.a_blanc {
            noter(format!("à blanc, {motif:?} : {quoi}"));
            continue;
        }
        let resultat = match &geste {
            Geste::Poser { numero, pose, .. } => affectations::poser(*numero, pose),
            Geste::Retirer { numero, pose } => affectations::retirer(*numero, pose.sens),
            Geste::Oublier { .. } => Ok(()),
        };
        match resultat {
            Ok(()) => {
                noter(format!("{motif:?} : {quoi}"));
                match geste {
                    Geste::Poser { pose, reprise, .. } => {
                        if reprise && motif == Motif::Changement {
                            bras_de_fer |= e.garde_fou_regles.noter(maintenant);
                            if force {
                                annule = Some(regles::regle_de(&regles, &pose.chemin).map(|r| r.nom.clone()).unwrap_or_default());
                            }
                        }
                        e.affectations.noter(pose);
                    }
                    Geste::Retirer { pose, .. } | Geste::Oublier { pose } => e.affectations.retirer(&pose),
                }
            }
            Err(refus) if affectations::pas_pret(refus) => pas_prets = true,
            Err(refus) => {
                noter(format!("{motif:?} : {quoi} : {refus}"));
                refuse |= matches!(refus, Refus::Interface(_));
            }
        }
    }
    if e.affectations != avant
        && let Err(erreur) = e.affectations.enregistrer()
    {
        noter(format!("affectations non enregistrées : {erreur}"));
    }
    if pas_prets && e.essais_regles < ESSAIS_REGLES {
        e.essais_regles += 1;
        prevoir_regles(e, motif, NOUVEL_ESSAI_REGLES);
    }
    if refuse && !e.refus_signale {
        e.refus_signale = true;
        notifier(e, textes::refus_de_windows());
        chercher_maj(e);
    } else if bras_de_fer {
        noter("pause des règles : un autre logiciel change sans cesse les appareils");
        notifier(e, textes::bras_de_fer());
    } else if let Some(logiciel) = annule
        && e.derniere_annulation.is_none_or(|t| maintenant.duration_since(t) > ENTRE_DEUX_ANNULATIONS)
    {
        e.derniere_annulation = Some(maintenant);
        notifier(e, textes::regle_remise(&logiciel, &nom));
    }
}

fn decrire_geste(geste: &Geste, vue: &Vue) -> String {
    let (pose, suite) = match geste {
        Geste::Poser { pose, .. } => {
            let appareils = if pose.sens == Sens::Sortie { &vue.sorties } else { &vue.entrees };
            (pose, appareils.iter().find(|a| a.id == pose.id).map_or(pose.id.clone(), |a| a.nom.clone()))
        }
        Geste::Retirer { pose, .. } => (pose, "appareil par défaut".into()),
        Geste::Oublier { pose } => (pose, "choix fait dans Windows, laissé".into()),
    };
    let fichier = pose.chemin.rsplit('\\').next().unwrap_or_default();
    format!("{fichier}, {} → {suite}", if pose.sens == Sens::Sortie { "sortie" } else { "micro" })
}

/// Désinstallation : Windows ne garde plus rien de ce que Nostos a posé.
pub fn rendre_les_logiciels() {
    let a_rendre = Affectations::lire();
    crate::ouvrir_com(windows::Win32::System::Com::COINIT_MULTITHREADED);
    if let Ok(audio) = Audio::ouvrir()
        && let Ok(vue) = audio.vue()
    {
        let usages = affectations::usages(audio.enumerateur(), &vue);
        for geste in a_rendre.examiner(&[], false, &vue, &usages, Motif::Appliquer) {
            if let Geste::Retirer { numero, pose } = geste {
                let _ = affectations::retirer(numero, pose.sens);
            }
        }
    }
    a_rendre.poses().iter().for_each(affectations::oublier);
}

/// Règles du profil, et ce que Windows garde pour les logiciels ouverts (`--etat`).
pub fn decrire_regles(audio: &Audio, vue: &Vue, reglages: &Reglages) -> String {
    let mut s = String::new();
    let regles = reglages.profil().map(|p| p.logiciels.as_slice()).unwrap_or_default();
    if !regles.is_empty() {
        s += "Règles par logiciel\n";
    }
    for r in regles {
        let noms = Sens::TOUS.map(|sens| r.appareil(sens).map_or("-", |a| a.nom.as_str()));
        s += &format!("    {} ({}) : sortie {}, micro {}\n", r.nom, r.chemin, noms[0], noms[1]);
    }
    let usages = affectations::usages(audio.enumerateur(), vue);
    if !usages.is_empty() {
        s += "Logiciels qui ont un son ouvert\n";
    }
    for u in usages {
        let sens = if u.sens == Sens::Sortie { "sortie" } else { "micro" };
        let appareils = if u.sens == Sens::Sortie { &vue.sorties } else { &vue.entrees };
        let garde = match &u.actuel {
            None => "par défaut",
            Some(id) => appareils.iter().find(|a| a.id == *id).map_or(id.as_str(), |a| a.nom.as_str()),
        };
        let regle = regles::regle_de(regles, &u.chemin).map(|r| format!("   [règle : {}]", r.nom)).unwrap_or_default();
        s += &format!("    {} ({}), {sens} : {garde}{regle}\n", u.chemin, u.numero);
    }
    s
}

/// Ce que `diffusion` a besoin de savoir du PC. La liste des programmes ouverts
/// n'est lue qu'une fois par examen, et seulement si une place n'est pas en ordre.
struct Terrain<'a> {
    audio: &'a Audio,
    vue: &'a Vue,
    ouverts: OnceCell<Vec<Programme>>,
}

impl Regard for Terrain<'_> {
    fn usage(&self, appareil: &str) -> Vec<Programme> {
        let usage = self.audio.utilisateurs(appareil).unwrap_or_default();
        match self.vue.entrees.iter().find(|a| a.id == appareil) {
            None => usage,
            Some(micro) => {
                let sorties = self.vue.sorties.iter();
                let sorties = sorties.map(|a| (a.nom.as_str(), self.audio.utilisateurs(&a.id).unwrap_or_default()));
                diffusion::usage_d_un_micro(&micro.nom, usage, sorties)
            }
        }
    }

    fn ouverts(&self) -> Vec<Programme> {
        self.ouverts.get_or_init(audio::programmes_ouverts).clone()
    }

    fn materiel(&self, appareil: &str) -> bool {
        self.audio.materiel(appareil)
    }
}

/// Places qu'un lancement de Nostos laisserait maintenant à un autre logiciel (`--etat`).
pub fn places_laissees(audio: &Audio, vue: &Vue, reglages: &Reglages) -> Vec<Place> {
    let terrain = Terrain { audio, vue, ouverts: OnceCell::new() };
    let mut diffusion = Diffusion::default();
    let Some(profil) = reglages.profil() else { return Vec::new() };
    Place::TOUTES
        .into_iter()
        .filter(|place| {
            let Some(voulu) = profil.appareil(*place) else { return false };
            let cible = trouver(voulu, vue.appareils(*place));
            let constat = Constat { defaut: vue.defaut(*place), cible: cible.as_deref(), ouverture: false };
            // Sans l'appareil du profil, Nostos n'a de toute façon rien à remettre.
            cible.is_some() && diffusion.suivre(*place, constat, &terrain, Instant::now()) == Avis::Tenue
        })
        .collect()
}

/// Repère les places qu'un logiciel de diffusion à distance tient, et le note au journal.
fn suivre_diffusion(
    diffusion: &mut Diffusion,
    passer_outre: bool,
    ouverture: bool,
    audio: &Audio,
    profil: &Profil,
    vue: &Vue,
    maintenant: Instant,
) -> [Avis; 4] {
    if passer_outre {
        diffusion.oublier();
        return Default::default();
    }
    let terrain = Terrain { audio, vue, ouverts: OnceCell::new() };
    Place::TOUTES.map(|place| {
        let Some(voulu) = profil.appareil(place) else { return Avis::Rien };
        let cible = trouver(voulu, vue.appareils(place));
        let tenait = diffusion.tient(place);
        let constat = Constat { defaut: vue.defaut(place), cible: cible.as_deref(), ouverture };
        let avis = diffusion.suivre(place, constat, &terrain, maintenant);
        match (tenait, diffusion.tient(place)) {
            (false, true) => {
                let (id, nom) = vue.defaut(place).unwrap_or_default();
                let noms: Vec<_> = terrain.usage(id).into_iter().map(|p| p.nom).collect();
                let qui = if noms.is_empty() { "aucun programme visible".into() } else { noms.join(", ") };
                noter(format!("appareil de diffusion, laissé en place : {} ({nom} ; {qui})", textes::place(place)));
            }
            (true, false) => noter(format!("fin de la diffusion : {}", textes::place(place))),
            _ => {}
        }
        avis
    })
}

/// L'appareil a pu être débranché entre la lecture et le réglage : ce n'est pas
/// Windows qui refuse.
fn appareil_parti(audio: &Audio, place: Place, id: &str, refus: Refus) -> bool {
    !matches!(refus, Refus::Interface(_))
        && audio.vue().is_ok_and(|v| !v.appareils(place).iter().any(|a| a.id == id))
}

fn nom_de(vue: &Vue, place: Place, id: &str) -> String {
    vue.appareils(place).iter().find(|a| a.id == id).map(|a| a.nom.clone()).unwrap_or_else(|| id.to_string())
}

fn suivre_absents(e: &mut Etat, absents: Vec<Place>) {
    e.absents_signales.retain(|p| absents.contains(p));
    let nouveaux = absents.iter().any(|p| !e.absents.contains(p));
    e.absents = absents;
    if e.absents.iter().all(|p| e.absents_signales.contains(p)) {
        arreter(e, MIN_ABSENTS);
    } else if nouveaux {
        let delai = delai_absents(e.lancement.ouverture_de_session, e.lance_a.elapsed());
        minuterie(e, MIN_ABSENTS, delai);
    }
}

fn delai_absents(ouverture_de_session: bool, depuis_le_lancement: Duration) -> Duration {
    let ouverture = if ouverture_de_session { ABSENTS_OUVERTURE } else { Duration::ZERO };
    ouverture.saturating_sub(depuis_le_lancement).max(ABSENTS)
}

fn noms_absents(e: &Etat) -> Vec<String> {
    let Some(profil) = e.reglages.profil() else { return Vec::new() };
    let mut noms: Vec<String> = Vec::new();
    for nom in e.absents.iter().filter_map(|p| profil.appareil(*p)).map(|a| a.nom.clone()) {
        if !noms.contains(&nom) {
            noms.push(nom);
        }
    }
    noms
}

fn signaler_absents(e: &mut Etat) {
    let noms = noms_absents(e);
    e.absents_signales = e.absents.clone();
    if noms.is_empty() {
        return;
    }
    noter(format!("en attente de : {}", noms.join(", ")));
    if e.reglages.messages {
        notifier(e, textes::appareils_absents(&noms));
    }
}

fn relire_reglages(e: &mut Etat) {
    let Lecture::Lus(neufs) = Reglages::lire() else { return };
    let avant = e.reglages.profil().cloned();
    e.reglages = neufs;
    let apres = e.reglages.profil().cloned();
    // Un simple changement de nom ne remet pas le son en place.
    let logiciels = avant.as_ref().map(|p| &p.logiciels) != apres.as_ref().map(|p| &p.logiciels);
    let meme = match (&avant, &apres) {
        (Some(a), Some(b)) => Place::TOUTES.iter().all(|p| a.appareil(*p) == b.appareil(*p)) && a.force == b.force,
        (None, None) => true,
        _ => false,
    };
    if !meme {
        appliquer(e);
    } else {
        // Les appareils par défaut n'ont pas à bouger pour une règle.
        if logiciels {
            e.essais_regles = 0;
            prevoir_regles(e, Motif::Appliquer, Duration::from_millis(10));
        }
        rafraichir(e);
    }
}

/// Remet le profil actif en entier.
fn appliquer(e: &mut Etat) {
    e.motif_impose = Some(Motif::Appliquer);
    e.garde_fou.oublier();
    e.garde_fou_regles.oublier();
    e.essais_regles = 0;
    e.refus_signale = false;
    examiner(e);
}

fn enregistrer(e: &Etat) {
    if let Err(erreur) = e.reglages.enregistrer() {
        noter(format!("réglages non enregistrés : {erreur}"));
    }
}

// ---------------------------------------------------------------------------
// Mise à jour
// ---------------------------------------------------------------------------

fn chercher_maj(e: &mut Etat) {
    if e.recherche_en_cours {
        return;
    }
    e.recherche_en_cours = true;
    let adresse = e.fenetre.0 as isize;
    maj::chercher(e.reglages.mises_a_jour || e.recherche_demandee, move |r| {
        poster(adresse, MSG_MAJ, Box::into_raw(Box::new(r)) as usize);
    });
}

fn reponse_maj(e: &mut Etat, resultat: Resultat) {
    e.recherche_en_cours = false;
    let demandee = std::mem::take(&mut e.recherche_demandee);
    minuterie(e, MIN_MAJ, RYTHME_MAJ);
    match resultat {
        Resultat::AJour => {
            if demandee {
                notifier(e, textes::a_jour());
            }
        }
        Resultat::Disponible(info) => {
            let version = maj::version(&info);
            if e.maj.as_ref().is_none_or(|m| maj::version(m) != version) {
                notifier(e, textes::maj_disponible(&version));
            }
            e.maj = Some(info);
        }
        Resultat::Prete(info) => {
            e.maj = Some(info);
            e.maj_prete = true;
            installer_si_possible(e);
        }
        Resultat::Echec(erreur) => {
            noter(format!("mise à jour : {erreur}"));
            if demandee {
                notifier(e, textes::maj_impossible());
            }
        }
    }
    if e.prudent {
        ouvrir_audio(e);
    }
}

/// Installe la version rapatriée : Nostos se ferme, Velopack le remplace et le
/// relance. Le son ne bouge pas, Windows garde les appareils en place.
fn installer_si_possible(e: &mut Etat) {
    let Some(info) = &e.maj else { return };
    if crate::fenetre::ouverte() {
        minuterie(e, MIN_MAJ, MAJ_REPORTEE);
        return;
    }
    let version = maj::version(info);
    if !maj::essai_permis(&version) {
        noter(format!("mise à jour {version} : déjà tentée sans succès, laissée de côté"));
        e.maj_prete = false;
        return;
    }
    noter(format!("mise à jour vers {version}"));
    match maj::installer(info, e.lancement.a_blanc) {
        Ok(()) => unsafe { PostQuitMessage(0) },
        Err(erreur) => {
            noter(format!("mise à jour : {erreur}"));
            e.maj_prete = false;
        }
    }
}

// ---------------------------------------------------------------------------
// Icône et messages
// ---------------------------------------------------------------------------

fn aspect(e: &Etat) -> Aspect {
    if !e.absents.is_empty() {
        Aspect::Attente
    } else if e.reglages.profil().is_some_and(|p| p.force) {
        Aspect::Force
    } else {
        Aspect::Normal
    }
}

fn charger_icone(numero: usize, mesure: SYSTEM_METRICS_INDEX) -> HICON {
    unsafe {
        let taille = GetSystemMetricsForDpi(mesure, GetDpiForSystem());
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        LoadImageW(Some(instance), PCWSTR(numero as *const u16), IMAGE_ICON, taille, taille, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
    }
}

fn icone_pour(aspect: Aspect) -> HICON {
    // Numéros des ressources posées par build.rs.
    let numero = match aspect {
        Aspect::Normal => 1,
        Aspect::Attente => 2,
        Aspect::Force => 3,
    };
    charger_icone(numero, SM_CXSMICON)
}

fn bulle(e: &Etat) -> String {
    let profil = e.reglages.profil();
    textes::bulle(profil.map(|p| p.nom.as_str()), profil.is_some_and(|p| p.force), noms_absents(e).len(), e.diffusion.prochain_examen().is_some())
}

fn donnees_icone(e: &Etat) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: e.fenetre, uID: 1, ..Default::default() }
}

fn copier(destination: &mut [u16], texte: &str) {
    let mut n = 0;
    for c in texte.chars() {
        let mut tampon = [0u16; 2];
        let unites = c.encode_utf16(&mut tampon);
        if n + unites.len() >= destination.len() {
            break;
        }
        destination[n..n + unites.len()].copy_from_slice(unites);
        n += unites.len();
    }
    destination[n] = 0;
}

fn poser_icone(e: &mut Etat, d: &mut NOTIFYICONDATAW) {
    let aspect = aspect(e);
    let ancienne = std::mem::replace(&mut e.icone, icone_pour(aspect));
    e.aspect = Some(aspect);
    d.uFlags |= NIF_ICON;
    d.hIcon = e.icone;
    if !ancienne.is_invalid() {
        let _ = unsafe { DestroyIcon(ancienne) };
    }
}

fn ajouter_icone(e: &mut Etat) {
    let mut d = donnees_icone(e);
    d.uFlags = NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    d.uCallbackMessage = MSG_ICONE;
    poser_icone(e, &mut d);
    e.bulle = bulle(e);
    copier(&mut d.szTip, &e.bulle);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

/// Redessine l'icône et l'info-bulle seulement si elles ont changé.
fn rafraichir(e: &mut Etat) {
    let b = bulle(e);
    let change = e.aspect != Some(aspect(e));
    if !change && e.bulle == b {
        return;
    }
    let mut d = donnees_icone(e);
    d.uFlags = NIF_TIP | NIF_SHOWTIP;
    copier(&mut d.szTip, &b);
    if change {
        poser_icone(e, &mut d);
    }
    e.bulle = b;
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// Message discret en bas à droite, sans son, gardé dans le centre de
/// notifications (directement là en mode « Ne pas déranger »).
fn notifier(e: &mut Etat, m: Message) {
    let adresse = e.fenetre.0 as isize;
    let envoi = notification::envoyer(&m, move || poster(adresse, MSG_MESSAGE_PERDU, 0));
    noter(format!("message : {}", m.titre));
    e.dernier_message = Some(m);
    if let Err(erreur) = envoi {
        noter(format!("notification refusée : {erreur}"));
        secourir_message(e);
    }
}

/// Windows a refusé la notification : le message passe par l'icône. Il s'affiche
/// alors sans rester dans l'historique.
fn secourir_message(e: &mut Etat) {
    let Some(m) = e.dernier_message.take() else { return };
    let mut d = donnees_icone(e);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
    // L'image reste chargée jusqu'à la fermeture : Windows la lit après avoir
    // rendu la main. Effacée trop tôt, le message disparaît sans erreur.
    d.hBalloonIcon = e.image;
    copier(&mut d.szInfoTitle, &m.titre);
    copier(&mut d.szInfo, &m.texte);
    let envoye = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool();
    noter(format!("message de secours {}", if envoye { "envoyé" } else { "refusé" }));
}

// ---------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------

fn ouvrir_menu(fenetre: HWND) {
    let Some(menu) = avec_etat(|e| construire_menu(e)).flatten() else { return };
    let choix = unsafe {
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // Sans cela, le menu ne se ferme pas quand on clique ailleurs.
        let _ = SetForegroundWindow(fenetre);
        let drapeaux = TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY;
        let choix = TrackPopupMenu(menu, drapeaux, point.x, point.y, None, fenetre, None);
        let _ = PostMessageW(Some(fenetre), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        choix.0 as usize
    };
    executer(choix);
}

fn construire_menu(e: &Etat) -> Option<HMENU> {
    let menu = unsafe { CreatePopupMenu().ok()? };
    let ajouter = |drapeaux: MENU_ITEM_FLAGS, id: usize, texte: &str| {
        // « & » souligne la lettre suivante dans un menu : il faut le doubler.
        let t = large(&texte.replace('&', "&&"));
        let _ = unsafe { AppendMenuW(menu, MF_STRING | drapeaux, id, PCWSTR(t.as_ptr())) };
    };
    let separer = || {
        let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, None) };
    };
    let coche = |oui: bool| if oui { MF_CHECKED } else { MENU_ITEM_FLAGS(0) };

    if e.reglages.profils.is_empty() {
        ajouter(MENU_ITEM_FLAGS(0), CMD_REGLAGES, textes::MENU_AUCUN_PROFIL);
        separer();
    } else {
        for (i, p) in e.reglages.profils.iter().enumerate() {
            let actif = i == e.reglages.actif;
            ajouter(coche(actif), CMD_PROFIL + i, &textes::raccourcir(&p.nom, 60));
            if actif {
                for nom in noms_absents(e) {
                    ajouter(MF_GRAYED, 0, &textes::menu_absent(&textes::raccourcir(&nom, 60)));
                }
            }
        }
        separer();
        ajouter(MENU_ITEM_FLAGS(0), CMD_REMETTRE, textes::MENU_REMETTRE);
        ajouter(coche(e.reglages.profil().is_some_and(|p| p.force)), CMD_FORCE, textes::MENU_FORCE);
        separer();
        ajouter(MENU_ITEM_FLAGS(0), CMD_REGLAGES, textes::MENU_REGLAGES);
    }
    ajouter(coche(demarrage::actif()), CMD_DEMARRAGE, textes::MENU_DEMARRAGE);
    match &e.maj {
        _ if e.recherche_en_cours => ajouter(MF_GRAYED, 0, textes::MENU_CHERCHE),
        Some(info) => ajouter(MENU_ITEM_FLAGS(0), CMD_MAJ, &textes::menu_installer(&maj::version(info))),
        None => ajouter(MENU_ITEM_FLAGS(0), CMD_MAJ, textes::MENU_CHERCHER),
    }
    separer();
    ajouter(MF_GRAYED, 0, &textes::version());
    ajouter(MENU_ITEM_FLAGS(0), CMD_QUITTER, textes::MENU_QUITTER);
    Some(menu)
}

fn executer(choix: usize) {
    match choix {
        CMD_REMETTRE => {
            avec_etat(|e| {
                e.passer_outre = true;
                appliquer(e);
            });
        }
        CMD_FORCE => {
            avec_etat(|e| {
                let actif = e.reglages.actif;
                let Some(p) = e.reglages.profils.get_mut(actif) else { return };
                p.force = !p.force;
                let force = p.force;
                enregistrer(e);
                // Activer remet tout en place ; couper ne touche à rien.
                if force { appliquer(e) } else { rafraichir(e) }
            });
        }
        CMD_REGLAGES => ouvrir_reglages(),
        CMD_DEMARRAGE => demarrage::regler(!demarrage::actif()),
        CMD_MAJ => {
            avec_etat(|e| {
                e.recherche_demandee = true;
                chercher_maj(e);
            });
        }
        CMD_QUITTER => unsafe { PostQuitMessage(0) },
        n if n >= CMD_PROFIL => {
            avec_etat(|e| {
                let rang = n - CMD_PROFIL;
                if rang < e.reglages.profils.len() {
                    e.reglages.actif = rang;
                    enregistrer(e);
                    noter(format!("profil choisi : {}", e.reglages.profils[rang].nom));
                    appliquer(e);
                }
            });
        }
        _ => {}
    }
}

/// La fenêtre de réglages est un programme à part, lancé à la demande : une
/// fois fermée, elle ne pèse plus rien.
fn ouvrir_reglages() {
    if crate::fenetre::mettre_devant() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    if let Err(erreur) = std::process::Command::new(exe).arg(crate::fenetre::ARGUMENT).spawn() {
        noter(format!("fenêtre de réglages : {erreur}"));
    }
}

/// Le profil actif, comparé à ce que Windows annonce (`--etat`).
pub fn decrire(vue: &Vue, reglages: &Reglages) -> String {
    let mut s = String::new();
    for place in Place::TOUTES {
        s += &format!("{}\n", textes::place(place));
        let voulu = reglages.profil().and_then(|p| p.appareil(place));
        let cible = voulu.and_then(|v| trouver(v, vue.appareils(place)));
        for a in vue.appareils(place) {
            let defaut = vue.defauts[place.rang()].as_ref() == Some(&a.id);
            let profil = cible.as_ref() == Some(&a.id);
            s += &format!(
                "  {} {}{}\n",
                if defaut { "→" } else { " " },
                a.nom,
                if profil { "   [profil]" } else { "" }
            );
        }
        if let (Some(v), None) = (voulu, &cible) {
            s += &format!("    {}   [profil]\n", textes::absent(&v.nom));
        }
    }
    s
}

/// Menus sombres quand Windows est en mode sombre. Fonctions non documentées
/// d'uxtheme (numéros 135 et 136) ; si elles manquent, le menu reste clair.
fn menus_sombres() {
    unsafe {
        let Ok(module) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(f) = GetProcAddress(module, PCSTR(135 as *const u8)) {
            let regler: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            regler(1); // Suit le thème de Windows.
        }
        if let Some(f) = GetProcAddress(module, PCSTR(136 as *const u8)) {
            let vider: unsafe extern "system" fn() = std::mem::transmute(f);
            vider();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_appareil_absent_est_signale_vite_sauf_a_l_ouverture_de_session() {
        let s = Duration::from_secs;
        assert_eq!(delai_absents(false, s(0)), ABSENTS);
        assert_eq!(delai_absents(true, s(0)), s(20));
        assert_eq!(delai_absents(true, s(15)), s(5));
        assert_eq!(delai_absents(true, s(3600)), ABSENTS);
    }
}
