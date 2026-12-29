//! La fenêtre de réglages (`nostos.exe --reglages`), un programme à part.
//!
//! Chaque changement relit le fichier de réglages, le modifie et l'enregistre,
//! puis prévient l'icône : les deux programmes ne s'écrasent pas.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
use windows::core::{PCWSTR, w};

use crate::affectations;
use crate::audio::Audio;
use crate::logiciels::{self, Noms, Ouvert};
use crate::moteur::{Vue, trouver};
use crate::profils::{Appareil, Lecture, Place, Profil, Regle, Reglages};
use crate::regles::{self, Sens};
use crate::{appli, demarrage, textes};

slint::include_modules!();

pub const ARGUMENT: &str = "--reglages";
/// Titre de `ui/reglages.slint`.
const TITRE: PCWSTR = w!("Réglages de Nostos");

pub fn ouverte() -> bool {
    unsafe { FindWindowW(None, TITRE) }.is_ok_and(|f| !f.is_invalid())
}

pub fn mettre_devant() -> bool {
    unsafe {
        let Ok(f) = FindWindowW(None, TITRE) else { return false };
        if IsIconic(f).as_bool() {
            let _ = ShowWindow(f, SW_RESTORE);
        }
        SetForegroundWindow(f).as_bool()
    }
}

struct Controle {
    ui: slint::Weak<FenetreReglages>,
    audio: Option<Audio>,
    vue: Vue,
    reglages: Reglages,
    /// Profil affiché, pas forcément celui qui est utilisé.
    choisi: usize,
    choix: Rc<VecModel<Choix>>,
    /// Profils affichés, pour ne redessiner la liste que si elle change.
    lignes: Vec<LigneProfil>,
    regles: Rc<VecModel<LigneRegle>>,
    ouverts: Vec<Ouvert>,
    noms: Noms,
}

fn aide(place: Place) -> &'static str {
    match place {
        Place::Sortie => "Musique, jeux, vidéos.",
        Place::SortieCom => "Les voix, dans les applis d'appel.",
        Place::Micro => "Le micro de la plupart des applis.",
        Place::MicroCom => "Le micro des applis d'appel.",
    }
}

/// Profil tiré de ce que Windows utilise en ce moment.
fn depuis_windows(nom: String, vue: &Vue) -> Profil {
    let mut p = Profil { nom, ..Default::default() };
    for place in Place::TOUTES {
        p.regler(place, defaut(vue, place));
    }
    p
}

fn defaut(vue: &Vue, place: Place) -> Option<Appareil> {
    let id = vue.defauts[place.rang()].as_ref()?;
    vue.appareils(place).iter().find(|a| &a.id == id).cloned()
}

/// Options d'une liste : « Ne pas toucher », les appareils présents, puis celui
/// du profil s'il manque.
fn options(voulu: Option<&Appareil>, presents: &[Appareil]) -> (Vec<String>, usize, bool) {
    let mut noms = vec![textes::NE_PAS_TOUCHER.to_string()];
    noms.extend(presents.iter().map(|a| a.nom.clone()));
    let Some(voulu) = voulu else { return (noms, 0, false) };
    match trouver(voulu, presents).and_then(|id| presents.iter().position(|a| a.id == id)) {
        Some(i) => (noms, i + 1, false),
        None => {
            noms.push(textes::absent(&voulu.nom));
            let rang = noms.len() - 1;
            (noms, rang, true)
        }
    }
}

fn modele(noms: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(noms.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

fn ligne_de_regle(r: &Regle, vue: &Vue) -> LigneRegle {
    let (sorties, rang_sortie, _) = options(r.sortie.as_ref(), &vue.sorties);
    let (micros, rang_micro, _) = options(r.micro.as_ref(), &vue.entrees);
    LigneRegle {
        nom: r.nom.as_str().into(),
        detail: if r.dossier { format!("Dossier : {}", r.chemin) } else { r.chemin.clone() }.into(),
        sorties: modele(sorties),
        rang_sortie: rang_sortie as i32,
        micros: modele(micros),
        rang_micro: rang_micro as i32,
    }
}

fn memes_lignes(a: &LigneRegle, b: &LigneRegle) -> bool {
    a.nom == b.nom
        && a.detail == b.detail
        && a.rang_sortie == b.rang_sortie
        && a.rang_micro == b.rang_micro
        && a.sorties.iter().eq(b.sorties.iter())
        && a.micros.iter().eq(b.micros.iter())
}

impl Controle {
    fn lire_audio(&mut self) {
        if self.audio.is_none() {
            self.audio = Audio::ouvrir().ok();
        }
        if let Some(vue) = self.audio.as_ref().and_then(|a| a.vue().ok()) {
            self.vue = vue;
        }
    }

    /// Relit, modifie, enregistre, prévient l'icône, réaffiche.
    fn modifier(&mut self, f: impl FnOnce(&mut Reglages, usize, &Vue)) {
        if let Lecture::Lus(r) = Reglages::lire() {
            self.reglages = r;
        }
        f(&mut self.reglages, self.choisi, &self.vue);
        let erreur = self.reglages.enregistrer().err();
        if let Some(ui) = self.ui.upgrade() {
            ui.set_erreur(erreur.map(|e| format!("Réglages non enregistrés : {e}")).unwrap_or_default().into());
        }
        appli::prevenir_reglages_changes();
        self.afficher();
    }

    fn modifier_profil(&mut self, f: impl FnOnce(&mut Profil, &Vue)) {
        self.modifier(|r, choisi, vue| {
            if let Some(p) = r.profils.get_mut(choisi) {
                f(p, vue);
            }
        });
    }

    fn afficher(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.choisi = self.choisi.min(self.reglages.profils.len().saturating_sub(1));
        let r = &self.reglages;
        let profils: Vec<LigneProfil> = r
            .profils
            .iter()
            .enumerate()
            .map(|(i, p)| LigneProfil { nom: p.nom.as_str().into(), actif: i == r.actif, force: p.force })
            .collect();
        if profils != self.lignes {
            ui.set_profils(ModelRc::new(VecModel::from(profils.clone())));
            self.lignes = profils;
        }
        ui.set_choisi(self.choisi as i32);
        ui.set_messages(r.messages);
        ui.set_mises_a_jour(r.mises_a_jour);
        ui.set_demarrage(demarrage::actif());
        let Some(p) = r.profils.get(self.choisi) else { return };
        // Pas pendant la frappe : un nom vide ou une espace en fin de nom ne sont
        // pas enregistrés, et ne doivent pas être corrigés sous les doigts.
        let saisi = ui.get_nom();
        if saisi.trim() != p.nom && !saisi.trim().is_empty() {
            ui.set_nom(p.nom.as_str().into());
        }
        ui.set_force(p.force);
        for (i, place) in Place::TOUTES.into_iter().enumerate() {
            let (noms, rang, absent) = options(p.appareil(place), self.vue.appareils(place));
            let noms: Vec<SharedString> = noms.into_iter().map(Into::into).collect();
            let ancien = self.choix.row_data(i);
            let memes = ancien.as_ref().is_some_and(|a| a.options.iter().eq(noms.iter().cloned()));
            if memes && ancien.is_some_and(|a| a.rang == rang as i32 && a.absent == absent) {
                continue;
            }
            let ligne = Choix {
                titre: textes::place(place).into(),
                aide: aide(place).into(),
                options: ModelRc::new(VecModel::from(noms)),
                rang: rang as i32,
                absent,
            };
            // La ligne est recréée, pour que la liste reprenne le rang voulu
            // même après un choix fait à la main.
            if i < self.choix.row_count() {
                self.choix.remove(i);
            }
            self.choix.insert(i, ligne);
        }
        self.afficher_regles();
    }

    fn afficher_regles(&mut self) {
        let regles = self.reglages.profils.get(self.choisi).map(|p| p.logiciels.as_slice()).unwrap_or_default();
        while self.regles.row_count() > regles.len() {
            self.regles.remove(self.regles.row_count() - 1);
        }
        for (i, r) in regles.iter().enumerate() {
            let ligne = ligne_de_regle(r, &self.vue);
            match self.regles.row_data(i) {
                Some(ancienne) if memes_lignes(&ancienne, &ligne) => continue,
                // Recréée, comme pour les appareils : la liste reprend le rang voulu.
                Some(_) => drop(self.regles.remove(i)),
                None => {}
            }
            self.regles.insert(i, ligne);
        }
    }

    /// Logiciels proposés, relus seulement quand la liste est à l'écran.
    fn afficher_ouverts(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !ui.get_ajout() {
            return;
        }
        let usages = self.audio.as_ref().map(|a| affectations::usages(a.enumerateur(), &self.vue)).unwrap_or_default();
        let regles = self.reglages.profils.get(self.choisi).map(|p| p.logiciels.as_slice()).unwrap_or_default();
        let mut ouverts = logiciels::ouverts(&usages, &mut self.noms);
        ouverts.retain(|o| !regles::deja_la(regles, &o.chemin, false));
        if ouverts == self.ouverts && ui.get_ouverts().row_count() == ouverts.len() {
            return;
        }
        let lignes: Vec<LigneLogiciel> = ouverts
            .iter()
            .map(|o| LigneLogiciel { nom: o.nom.as_str().into(), chemin: o.chemin.as_str().into(), son: o.son })
            .collect();
        ui.set_ouverts(ModelRc::new(VecModel::from(lignes)));
        self.ouverts = ouverts;
    }

    fn ajouter_regle(&mut self, chemin: String, dossier: bool) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_ajout(false);
        }
        let nom = if dossier { regles::nom_du_dossier(&chemin) } else { self.noms.nom(&chemin) };
        self.modifier_profil(|p, _| {
            if !regles::deja_la(&p.logiciels, &chemin, dossier) {
                p.logiciels.push(Regle { nom, chemin, dossier, sortie: None, micro: None });
            }
        });
    }

    fn regler_logiciel(&mut self, i: usize, sens: Sens, rang: usize) {
        // Déjà affiché : noté pour ne pas recréer la ligne sous le clavier.
        if let Some(mut ligne) = self.regles.row_data(i) {
            match sens {
                Sens::Sortie => ligne.rang_sortie = rang as i32,
                Sens::Micro => ligne.rang_micro = rang as i32,
            }
            self.regles.set_row_data(i, ligne);
        }
        self.modifier_profil(|p, vue| {
            let Some(r) = p.logiciels.get_mut(i) else { return };
            let presents = if sens == Sens::Sortie { &vue.sorties } else { &vue.entrees };
            match rang {
                0 => r.regler(sens, None),
                n if n <= presents.len() => r.regler(sens, Some(presents[n - 1].clone())),
                // L'appareil absent, déjà dans la règle.
                _ => {}
            }
        });
    }

    fn renommer(&mut self, nom: String) {
        self.modifier_profil(|p, _| p.nom = nom);
    }

    fn montrer(&mut self, rang: usize) {
        self.choisi = rang;
        if let (Some(ui), Some(p)) = (self.ui.upgrade(), self.reglages.profils.get(rang)) {
            ui.set_nom(p.nom.as_str().into());
        }
        self.afficher();
    }
}

pub fn lancer() {
    let _verrou = unsafe { CreateMutexW(None, true, w!("Local\\Nostos.Reglages")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        mettre_devant();
        return;
    }
    let ui = match FenetreReglages::new() {
        Ok(ui) => ui,
        Err(e) => {
            crate::journal::noter(format!("fenêtre de réglages : {e}"));
            return;
        }
    };
    ui.set_version(textes::version().into());
    let choix = Rc::new(VecModel::<Choix>::default());
    ui.set_choix(ModelRc::from(choix.clone()));
    let regles = Rc::new(VecModel::<LigneRegle>::default());
    ui.set_regles(ModelRc::from(regles.clone()));

    let mut c = Controle {
        ui: ui.as_weak(),
        audio: None,
        vue: Vue::default(),
        reglages: Reglages::default(),
        choisi: 0,
        choix,
        lignes: Vec::new(),
        regles,
        ouverts: Vec::new(),
        noms: Noms::default(),
    };
    c.lire_audio();
    match Reglages::lire() {
        Lecture::Lus(r) => c.reglages = r,
        // Premier lancement : un profil prêt à l'emploi, identique à ce que
        // Windows utilise déjà. Rien ne change dans le son.
        Lecture::Absents => {
            c.modifier(|r, _, vue| r.profils.push(depuis_windows(textes::PREMIER_PROFIL.into(), vue)));
        }
        Lecture::Illisibles => ui.set_erreur("Le fichier de réglages est illisible.".into()),
    }
    let actif = c.reglages.actif;
    c.montrer(actif);
    let c = Rc::new(RefCell::new(c));

    ui.on_choisir_profil({
        let c = c.clone();
        move |i| c.borrow_mut().montrer(i as usize)
    });
    ui.on_nouveau_profil({
        let c = c.clone();
        move || {
            let mut c = c.borrow_mut();
            c.modifier(|r, _, vue| {
                let noms: Vec<String> = r.profils.iter().map(|p| p.nom.clone()).collect();
                let nom = if noms.is_empty() { textes::PREMIER_PROFIL.into() } else { textes::nouveau_profil(&noms) };
                r.profils.push(depuis_windows(nom, vue));
            });
            let dernier = c.reglages.profils.len() - 1;
            c.montrer(dernier);
        }
    });
    ui.on_utiliser_profil({
        let c = c.clone();
        move || c.borrow_mut().modifier(|r, choisi, _| r.actif = choisi)
    });
    ui.on_supprimer_profil({
        let c = c.clone();
        move || {
            let mut c = c.borrow_mut();
            c.modifier(|r, choisi, _| {
                if choisi < r.profils.len() {
                    r.profils.remove(choisi);
                    if r.actif > choisi || r.actif >= r.profils.len() {
                        r.actif = r.actif.saturating_sub(1);
                    }
                }
            });
            let rang = c.choisi;
            c.montrer(rang);
        }
    });
    ui.on_renommer({
        let c = c.clone();
        move |nom| {
            let nom = nom.trim().to_string();
            if !nom.is_empty() {
                c.borrow_mut().renommer(nom);
            }
        }
    });
    ui.on_choisir_appareil({
        let c = c.clone();
        move |place, rang| {
            let mut c = c.borrow_mut();
            // La liste affiche déjà ce rang : la noter évite de la recréer, et
            // garde le clavier dessus.
            if let Some(mut ligne) = c.choix.row_data(place as usize) {
                ligne.rang = rang;
                c.choix.set_row_data(place as usize, ligne);
            }
            let place = Place::TOUTES[place as usize];
            c.modifier_profil(|p, vue| {
                let presents = vue.appareils(place);
                match rang as usize {
                    0 => p.regler(place, None),
                    n if n <= presents.len() => p.regler(place, Some(presents[n - 1].clone())),
                    // L'appareil absent, déjà dans le profil.
                    _ => {}
                }
            });
        }
    });
    ui.on_reprendre_windows({
        let c = c.clone();
        move || {
            let mut c = c.borrow_mut();
            c.lire_audio();
            c.modifier_profil(|p, vue| {
                for place in Place::TOUTES {
                    p.regler(place, defaut(vue, place));
                }
            });
        }
    });
    ui.on_choisir_sortie_logiciel({
        let c = c.clone();
        move |i, rang| c.borrow_mut().regler_logiciel(i as usize, Sens::Sortie, rang as usize)
    });
    ui.on_choisir_micro_logiciel({
        let c = c.clone();
        move |i, rang| c.borrow_mut().regler_logiciel(i as usize, Sens::Micro, rang as usize)
    });
    ui.on_retirer_logiciel({
        let c = c.clone();
        move |i| {
            c.borrow_mut().modifier_profil(|p, _| {
                if (i as usize) < p.logiciels.len() {
                    p.logiciels.remove(i as usize);
                }
            })
        }
    });
    ui.on_ajouter_ouvert({
        let c = c.clone();
        move |i| {
            let mut c = c.borrow_mut();
            if let Some(o) = c.ouverts.get(i as usize).cloned() {
                c.ajouter_regle(o.chemin, false);
            }
        }
    });
    // Le choix fait dans la fenêtre de Windows revient par un message : elle vit sur un autre fil.
    let (envoi, recu) = std::sync::mpsc::channel::<(String, bool)>();
    ui.on_parcourir(move |dossier| {
        let envoi = envoi.clone();
        logiciels::demander(dossier, TITRE, move |chemin| {
            let _ = envoi.send((chemin, dossier));
        });
    });
    ui.on_regler_force({
        let c = c.clone();
        move |v| c.borrow_mut().modifier_profil(|p, _| p.force = v)
    });
    ui.on_regler_messages({
        let c = c.clone();
        move |v| c.borrow_mut().modifier(|r, _, _| r.messages = v)
    });
    ui.on_regler_mises_a_jour({
        let c = c.clone();
        move |v| c.borrow_mut().modifier(|r, _, _| r.mises_a_jour = v)
    });
    ui.on_regler_demarrage({
        let c = c.clone();
        move |v| {
            demarrage::regler(v);
            c.borrow_mut().afficher();
        }
    });

    // Fenêtre ouverte seulement : suit les branchements et les choix faits
    // depuis le menu de l'icône.
    let choisis = slint::Timer::default();
    choisis.start(slint::TimerMode::Repeated, Duration::from_millis(200), {
        let c = c.clone();
        move || {
            let mut c = c.borrow_mut();
            // La liste apparaît sans attendre le tour de garde d'une seconde.
            if c.ouverts.is_empty() {
                c.afficher_ouverts();
            }
            while let Ok((chemin, dossier)) = recu.try_recv() {
                c.ajouter_regle(chemin, dossier);
            }
        }
    });
    let suivi = slint::Timer::default();
    suivi.start(slint::TimerMode::Repeated, Duration::from_secs(1), {
        let c = c.clone();
        move || {
            let mut c = c.borrow_mut();
            c.lire_audio();
            if let Lecture::Lus(r) = Reglages::lire()
                && r != c.reglages
            {
                c.reglages = r;
            }
            c.afficher();
            c.afficher_ouverts();
        }
    });
    if let Err(e) = ui.run() {
        crate::journal::noter(format!("fenêtre de réglages : {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str) -> Appareil {
        Appareil { id: id.into(), nom: format!("Appareil {id}") }
    }

    #[test]
    fn options_d_une_liste() {
        let presents = [app("a"), app("b")];
        assert_eq!(options(None, &presents).1, 0);
        assert_eq!(options(Some(&app("b")), &presents).1, 2);
        let (noms, rang, absent) = options(Some(&app("z")), &presents);
        assert_eq!((noms.len(), rang, absent), (4, 3, true));
        assert_eq!(noms[3], "Appareil z (non détecté)");
    }

    /// Dessine la fenêtre hors écran, en pixels RVB bruts : pour la regarder sans
    /// rien ouvrir, et pour les captures de la vitrine. Appareils inventés.
    /// `NOSTOS_APERCU=<dossier>`, dans les deux thèmes.
    #[test]
    #[ignore = "écrit des images"]
    fn apercu() {
        use slint::language::ColorScheme;
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        use slint::platform::{Platform, WindowAdapter, WindowEvent};
        struct HorsEcran(Rc<MinimalSoftwareWindow>);
        impl Platform for HorsEcran {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        const ECHELLE: f32 = 2.0;
        let dossier = std::path::PathBuf::from(std::env::var("NOSTOS_APERCU").unwrap());
        let fenetre = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(HorsEcran(fenetre.clone()))).unwrap();
        let ui = FenetreReglages::new().unwrap();
        ui.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: ECHELLE });

        let nomme = |nom: &str| Appareil { id: nom.into(), nom: nom.into() };
        let sorties = [nomme("Enceintes (Carte son USB)"), nomme("Casque (Casque sans fil)"), nomme("Écran (HDMI)")];
        let entrees = [nomme("Micro (Micro USB)"), nomme("Micro (Casque sans fil)"), nomme("Micro (Webcam)")];
        let remplir = |voulus: [&Appareil; 4]| {
            let choix: Vec<Choix> = Place::TOUTES
                .into_iter()
                .zip(voulus)
                .map(|(place, v)| {
                    let presents = if place.est_sortie() { &sorties } else { &entrees };
                    let (noms, rang, absent) = options(Some(v), presents);
                    let noms: Vec<SharedString> = noms.into_iter().map(Into::into).collect();
                    Choix {
                        titre: textes::place(place).into(),
                        aide: aide(place).into(),
                        options: ModelRc::new(VecModel::from(noms)),
                        rang: rang as i32,
                        absent,
                    }
                })
                .collect();
            ui.set_choix(ModelRc::new(VecModel::from(choix)));
        };
        let profils = |actif: usize, force: bool| {
            let noms = ["Bureau", "Réunion", "Jeu", "Salon"];
            let lignes = noms.iter().enumerate().map(|(i, n)| LigneProfil {
                nom: (*n).into(),
                actif: i == actif,
                force: i == actif && force,
            });
            ui.set_profils(ModelRc::new(VecModel::from(lignes.collect::<Vec<_>>())));
            ui.set_force(force);
        };
        ui.set_demarrage(true);
        ui.set_messages(true);
        ui.set_mises_a_jour(true);
        ui.set_version(textes::version().into());
        ui.set_nom("Bureau".into());
        ui.show().unwrap();

        let parti = nomme("Casque (Casque Bluetooth)");
        let console = |nom: &str| nomme(&format!("{nom} (Console de streaming)"));
        let vue_regles = Vue {
            sorties: ["Système", "Jeu", "Chat", "Musique"].map(console).into(),
            entrees: vec![console("Micro")],
            ..Default::default()
        };
        let regle = |nom: &str, chemin: &str, dossier: bool, sortie: usize, micro: bool| Regle {
            nom: nom.into(),
            chemin: chemin.into(),
            dossier,
            sortie: Some(vue_regles.sorties[sortie].clone()),
            micro: micro.then(|| vue_regles.entrees[0].clone()),
        };
        let regles = [
            regle("Bibliothèque de jeux", r"D:\Jeux", true, 1, false),
            regle("Navigateur", r"C:\Program Files\Navigateur\navigateur.exe", false, 3, false),
            regle("Appels", r"C:\Program Files\Appels\appels.exe", false, 2, true),
        ];
        let ouverts = [("Lecteur de musique", "lecteur", true), ("Montage vidéo", "montage", true), ("Bloc de notes", "notes", false)];
        let ouverts: Vec<LigneLogiciel> = ouverts
            .iter()
            .map(|(nom, f, son)| LigneLogiciel { nom: (*nom).into(), chemin: format!(r"C:\Program Files\{f}\{f}.exe").into(), son: *son })
            .collect();
        ui.set_ouverts(ModelRc::new(VecModel::from(ouverts)));
        // Nom, taille de la fenêtre, mode forcé, appareil absent.
        for (vue, l, h, force, absent, avec_regles, ajout) in [
            ("profil", 880u32, 550u32, false, false, false, false),
            ("absent", 880, 550, false, true, false, false),
            ("entiere", 880, 960, true, false, false, false),
            ("logiciels", 880, 1330, false, false, true, false),
            ("ajout", 880, 1330, false, false, false, true),
        ] {
            let lignes: Vec<LigneRegle> = if avec_regles { regles.iter().map(|r| ligne_de_regle(r, &vue_regles)).collect() } else { Vec::new() };
            ui.set_regles(ModelRc::new(VecModel::from(lignes)));
            ui.set_ajout(ajout);
            profils(0, force);
            remplir([&sorties[0], if absent { &parti } else { &sorties[1] }, &entrees[0], &entrees[0]]);
            let (lp, hp) = ((l as f32 * ECHELLE) as u32, (h as f32 * ECHELLE) as u32);
            fenetre.set_size(slint::PhysicalSize::new(lp, hp));
            for (theme, couleurs) in [("clair", ColorScheme::Light), ("sombre", ColorScheme::Dark)] {
                ui.global::<Palette>().set_color_scheme(couleurs);
                // Les interrupteurs glissent : l'image se prend une fois arrivés.
                std::thread::sleep(Duration::from_millis(400));
                slint::platform::update_timers_and_animations();
                let mut pixels = vec![slint::Rgb8Pixel::default(); (lp * hp) as usize];
                for _ in 0..2 {
                    fenetre.request_redraw();
                    fenetre.draw_if_needed(|r| {
                        r.render(&mut pixels, lp as usize);
                    });
                    std::thread::sleep(Duration::from_millis(400));
                    slint::platform::update_timers_and_animations();
                }
                fenetre.request_redraw();
                fenetre.draw_if_needed(|r| {
                    r.render(&mut pixels, lp as usize);
                });
                let octets: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                std::fs::write(dossier.join(format!("{vue}-{theme}-{lp}x{hp}.rgb")), octets).unwrap();
            }
        }
    }
}
