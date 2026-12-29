//! Les règles de Nostos, sans aucun appel à Windows : à partir de ce que
//! Windows annonce (appareils présents, appareils par défaut) et du profil
//! actif, dire ce qu'il faut remettre en place.
//!
//! - Mode normal : le profil est remis au démarrage, au changement de profil et
//!   au retour d'un de ses appareils. Un changement fait à la main est respecté
//!   jusque-là ; un changement fait par Windows juste après un branchement est
//!   annulé.
//! - Mode forcé : tout écart est annulé, même fait à la main.
//!
//! Dans les deux modes, une place tenue par un logiciel de diffusion à distance
//! est laissée en l'état (voir `diffusion`).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::diffusion::Avis;
use crate::profils::{Appareil, Place, Profil};

/// Ce que Windows annonce à un instant donné.
#[derive(Clone, Debug, Default)]
pub struct Vue {
    pub sorties: Vec<Appareil>,
    pub entrees: Vec<Appareil>,
    /// Identifiant de l'appareil par défaut pour chaque place.
    pub defauts: [Option<String>; 4],
}

impl Vue {
    pub fn appareils(&self, place: Place) -> &[Appareil] {
        if place.est_sortie() { &self.sorties } else { &self.entrees }
    }

    /// Appareil par défaut : identifiant et nom.
    pub fn defaut(&self, place: Place) -> Option<(&str, &str)> {
        let id = self.defauts[place.rang()].as_deref()?;
        let nom = self.appareils(place).iter().find(|a| a.id == id).map_or("", |a| a.nom.as_str());
        Some((id, nom))
    }

    fn present(&self, place: Place, id: &str) -> bool {
        self.appareils(place).iter().any(|a| a.id == id)
    }
}

/// Pourquoi l'état est réexaminé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motif {
    /// Lancement de Nostos ou choix d'un profil : le profil s'applique en entier.
    Appliquer,
    /// Relance après une mise à jour : rien ne doit bouger, ce qui diffère du
    /// profil est pris pour un choix fait à la main.
    Reprise,
    /// Un appareil vient d'arriver ou de partir, ou la session vient de
    /// s'ouvrir : ce qui a changé vient de Windows.
    Branchement,
    /// L'appareil par défaut a changé sans branchement : c'est la personne (ou
    /// un autre logiciel).
    Changement,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub place: Place,
    pub id: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Decision {
    pub actions: Vec<Action>,
    /// Places dont un changement fait à la main vient d'être annulé (mode forcé).
    pub annules: Vec<Place>,
}

#[derive(Default)]
pub struct Moteur {
    /// Appareil choisi à la main, gardé à la place de celui du profil.
    ecarts: [Option<String>; 4],
    /// L'appareil du profil était là au dernier examen.
    presents: [bool; 4],
}

impl Moteur {
    /// `avis` : ce que `diffusion` a constaté pour chaque place.
    pub fn examiner(&mut self, profil: &Profil, vue: &Vue, motif: Motif, avis: &[Avis; 4]) -> Decision {
        let mut decision = Decision::default();
        for place in Place::TOUTES {
            let i = place.rang();
            // Un changement fait par un logiciel n'est pas un choix de la personne.
            let motif = match avis[i] {
                Avis::Logiciel if motif == Motif::Changement => Motif::Branchement,
                _ => motif,
            };
            let Some(voulu) = profil.appareil(place) else {
                self.ecarts[i] = None;
                self.presents[i] = false;
                continue;
            };
            let cible = trouver(voulu, vue.appareils(place));
            let defaut = vue.defauts[i].clone();
            let revenu = cible.is_some() && !self.presents[i];
            self.presents[i] = cible.is_some();

            if avis[i] == Avis::Tenue {
                // Rien n'est changé ni retenu ; au retour de l'appareil du profil, c'est lui qui
                // reprendra la place une fois la diffusion finie.
                if motif == Motif::Appliquer || revenu || profil.force {
                    self.ecarts[i] = None;
                }
                continue;
            }

            if motif == Motif::Reprise {
                self.ecarts[i] = if profil.force || defaut == cible { None } else { defaut.clone() };
            } else if motif == Motif::Appliquer || revenu || profil.force {
                self.ecarts[i] = None;
            }
            // L'appareil choisi à la main est parti : retour au profil.
            if self.ecarts[i].as_ref().is_some_and(|id| !vue.present(place, id)) {
                self.ecarts[i] = None;
            }
            if motif == Motif::Changement && !revenu && !profil.force {
                self.ecarts[i] = if defaut == cible { None } else { defaut.clone() };
            }

            let Some(attendu) = self.ecarts[i].clone().or(cible) else { continue };
            if defaut.as_deref() != Some(attendu.as_str()) {
                if motif == Motif::Changement && profil.force && !revenu {
                    decision.annules.push(place);
                }
                decision.actions.push(Action { place, id: attendu });
            }
        }
        decision
    }

    /// Places du profil dont l'appareil n'est pas là.
    pub fn absents(profil: &Profil, vue: &Vue) -> Vec<Place> {
        Place::TOUTES
            .into_iter()
            .filter(|p| profil.appareil(*p).is_some_and(|a| trouver(a, vue.appareils(*p)).is_none()))
            .collect()
    }
}

/// Retrouve un appareil du profil parmi ceux qui sont présents : par son
/// identifiant, sinon par son nom. Windows donne parfois un nouvel identifiant à
/// un appareil branché sur une autre prise ; le nom ne sert que s'il désigne un
/// seul appareil.
pub fn trouver(voulu: &Appareil, presents: &[Appareil]) -> Option<String> {
    if let Some(a) = presents.iter().find(|a| a.id == voulu.id) {
        return Some(a.id.clone());
    }
    let nom = nom_stable(&voulu.nom);
    let mut memes = presents.iter().filter(|a| !nom.is_empty() && nom_stable(&a.nom) == nom);
    match (memes.next(), memes.next()) {
        (Some(seul), None) => Some(seul.id.clone()),
        _ => None,
    }
}

/// Nom sans le numéro que Windows ajoute quand un appareil change de prise :
/// « Micro (2- RODECaster) » et « Micro (RODECaster) » sont le même.
fn nom_stable(nom: &str) -> String {
    let Some(debut) = nom.find('(') else { return nom.trim().to_string() };
    let (avant, apres) = nom.split_at(debut + 1);
    let chiffres = apres.chars().take_while(|c| c.is_ascii_digit()).count();
    let suite = &apres[chiffres..];
    match suite.strip_prefix("- ") {
        Some(reste) if chiffres > 0 => format!("{avant}{reste}"),
        _ => nom.to_string(),
    }
}

/// Évite un bras de fer sans fin avec un autre logiciel qui remettrait lui aussi
/// son propre appareil : au-delà de `MAX` remises en place en `FENETRE`, Nostos
/// s'arrête pendant `PAUSE`.
#[derive(Default)]
pub struct GardeFou {
    remises: VecDeque<Instant>,
    pause_jusqua: Option<Instant>,
}

impl GardeFou {
    const MAX: usize = 6;
    const FENETRE: Duration = Duration::from_secs(20);
    const PAUSE: Duration = Duration::from_secs(120);

    pub fn en_pause(&self, maintenant: Instant) -> bool {
        self.pause_jusqua.is_some_and(|fin| maintenant < fin)
    }

    /// Note une remise en place. Vrai si elle déclenche la pause.
    pub fn noter(&mut self, maintenant: Instant) -> bool {
        while self.remises.front().is_some_and(|t| maintenant.duration_since(*t) > Self::FENETRE) {
            self.remises.pop_front();
        }
        self.remises.push_back(maintenant);
        if self.remises.len() > Self::MAX {
            self.remises.clear();
            self.pause_jusqua = Some(maintenant + Self::PAUSE);
            return true;
        }
        false
    }

    pub fn oublier(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIEN: [Avis; 4] = [Avis::Rien; 4];

    fn app(id: &str, nom: &str) -> Appareil {
        Appareil { id: id.into(), nom: nom.into() }
    }

    fn profil(force: bool) -> Profil {
        Profil {
            nom: "Bureau".into(),
            sortie: Some(app("main", "Haut-parleurs (Console Main)")),
            sortie_com: Some(app("chat", "Haut-parleurs (Console Chat)")),
            micro: Some(app("mic", "Micro (Console Chat)")),
            micro_com: None,
            force,
            ..Default::default()
        }
    }

    /// Console branchée, écran et casque présents ; `defauts` dans l'ordre des places.
    fn vue(console: bool, casque: bool, defauts: [&str; 4]) -> Vue {
        let mut sorties = vec![app("ecran", "Écran (NVIDIA)")];
        let mut entrees = vec![app("webcam", "Micro (Webcam)")];
        if console {
            sorties.push(app("main", "Haut-parleurs (Console Main)"));
            sorties.push(app("chat", "Haut-parleurs (Console Chat)"));
            entrees.push(app("mic", "Micro (Console Chat)"));
        }
        if casque {
            sorties.push(app("casque", "Casque (USB)"));
        }
        Vue { sorties, entrees, defauts: defauts.map(|d| Some(d.to_string())) }
    }

    const EN_PLACE: [&str; 4] = ["main", "chat", "mic", "webcam"];

    fn ids(d: &Decision) -> Vec<(Place, &str)> {
        d.actions.iter().map(|a| (a.place, a.id.as_str())).collect()
    }

    #[test]
    fn au_demarrage_tout_est_remis() {
        let mut m = Moteur::default();
        let d = m.examiner(&profil(false), &vue(true, false, ["ecran", "ecran", "webcam", "webcam"]), Motif::Appliquer, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main"), (Place::SortieCom, "chat"), (Place::Micro, "mic")]);
        assert!(d.annules.is_empty());
    }

    #[test]
    fn une_place_vide_n_est_jamais_touchee() {
        let mut m = Moteur::default();
        for motif in [Motif::Appliquer, Motif::Branchement, Motif::Changement, Motif::Reprise] {
            let d = m.examiner(&profil(true), &vue(true, false, EN_PLACE), motif, &RIEN);
            assert_eq!(d, Decision::default(), "{motif:?}");
        }
    }

    #[test]
    fn appareil_absent_puis_revenu() {
        let mut m = Moteur::default();
        let p = profil(false);
        let sans = vue(false, false, ["ecran", "ecran", "webcam", "webcam"]);
        assert!(m.examiner(&p, &sans, Motif::Appliquer, &RIEN).actions.is_empty());
        assert_eq!(Moteur::absents(&p, &sans), [Place::Sortie, Place::SortieCom, Place::Micro]);
        // La console revient sans que Windows change lui-même quoi que ce soit.
        let d = m.examiner(&p, &vue(true, false, ["ecran", "ecran", "webcam", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(d.actions.len(), 3);
    }

    #[test]
    fn un_ecran_branche_ne_prend_pas_le_son() {
        let mut m = Moteur::default();
        let p = profil(false);
        m.examiner(&p, &vue(true, false, EN_PLACE), Motif::Appliquer, &RIEN);
        let d = m.examiner(&p, &vue(true, true, ["casque", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main")]);
    }

    #[test]
    fn un_choix_a_la_main_est_garde_en_mode_normal() {
        let mut m = Moteur::default();
        let p = profil(false);
        m.examiner(&p, &vue(true, true, EN_PLACE), Motif::Appliquer, &RIEN);
        let main = ["casque", "chat", "mic", "webcam"];
        assert!(m.examiner(&p, &vue(true, true, main), Motif::Changement, &RIEN).actions.is_empty());
        // Un autre branchement fait changer Windows : retour au choix fait à la main, pas au profil.
        let d = m.examiner(&p, &vue(true, true, ["ecran", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "casque")]);
        // Le casque choisi est débranché : retour au profil.
        let d = m.examiner(&p, &vue(true, false, ["ecran", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main")]);
    }

    #[test]
    fn le_retour_de_l_appareil_efface_le_choix_a_la_main() {
        let mut m = Moteur::default();
        let p = profil(false);
        m.examiner(&p, &vue(true, true, EN_PLACE), Motif::Appliquer, &RIEN);
        let sans = ["casque", "casque", "webcam", "webcam"];
        m.examiner(&p, &vue(false, true, sans), Motif::Branchement, &RIEN);
        m.examiner(&p, &vue(false, true, sans), Motif::Changement, &RIEN);
        let d = m.examiner(&p, &vue(true, true, sans), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main"), (Place::SortieCom, "chat"), (Place::Micro, "mic")]);
    }

    #[test]
    fn revenir_a_la_main_au_profil_efface_l_ecart() {
        let mut m = Moteur::default();
        let p = profil(false);
        m.examiner(&p, &vue(true, true, EN_PLACE), Motif::Appliquer, &RIEN);
        m.examiner(&p, &vue(true, true, ["casque", "chat", "mic", "webcam"]), Motif::Changement, &RIEN);
        m.examiner(&p, &vue(true, true, EN_PLACE), Motif::Changement, &RIEN);
        let d = m.examiner(&p, &vue(true, true, ["ecran", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main")]);
    }

    #[test]
    fn le_mode_force_annule_et_le_signale() {
        let mut m = Moteur::default();
        let p = profil(true);
        m.examiner(&p, &vue(true, true, EN_PLACE), Motif::Appliquer, &RIEN);
        let d = m.examiner(&p, &vue(true, true, ["casque", "chat", "mic", "webcam"]), Motif::Changement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main")]);
        assert_eq!(d.annules, [Place::Sortie]);
        // Un changement dû à un branchement s'annule sans message.
        let d = m.examiner(&p, &vue(true, true, ["ecran", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(d.actions.len(), 1);
        assert!(d.annules.is_empty());
    }

    #[test]
    fn apres_une_mise_a_jour_rien_ne_bouge() {
        let mut m = Moteur::default();
        let p = profil(false);
        let main = ["casque", "chat", "mic", "webcam"];
        assert!(m.examiner(&p, &vue(true, true, main), Motif::Reprise, &RIEN).actions.is_empty());
        let d = m.examiner(&p, &vue(true, true, ["ecran", "chat", "mic", "webcam"]), Motif::Branchement, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "casque")]);
        // En mode forcé, le profil reste la règle.
        let d = Moteur::default().examiner(&profil(true), &vue(true, true, main), Motif::Reprise, &RIEN);
        assert_eq!(ids(&d), [(Place::Sortie, "main")]);
    }

    #[test]
    fn retrouver_un_appareil_change_de_prise() {
        let voulu = app("ancien", "Micro (2- RODECaster Pro II Chat)");
        let presents = [app("neuf", "Micro (RODECaster Pro II Chat)"), app("x", "Micro (RODECaster Pro II Main)")];
        assert_eq!(trouver(&voulu, &presents).as_deref(), Some("neuf"));
        // Deux appareils du même nom : impossible de choisir.
        let doubles = [app("a", "Micro (3- USB)"), app("b", "Micro (USB)")];
        assert_eq!(trouver(&app("c", "Micro (USB)"), &doubles), None);
        assert_eq!(trouver(&app("b", "Micro (USB)"), &doubles).as_deref(), Some("b"));
        assert_eq!(nom_stable("Casque (3M Peltor)"), "Casque (3M Peltor)");
        assert_eq!(nom_stable("Casque"), "Casque");
    }

    #[test]
    fn le_garde_fou_arrete_un_bras_de_fer() {
        let mut g = GardeFou::default();
        let t = Instant::now();
        for i in 0..6 {
            assert!(!g.noter(t + Duration::from_secs(i)));
        }
        assert!(g.noter(t + Duration::from_secs(6)));
        assert!(g.en_pause(t + Duration::from_secs(60)));
        assert!(!g.en_pause(t + Duration::from_secs(200)));
        // Des remises espacées ne déclenchent rien.
        let mut g = GardeFou::default();
        for i in 0..50 {
            assert!(!g.noter(t + Duration::from_secs(i * 10)));
        }
    }
}
