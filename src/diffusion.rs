//! Laisser le son aux logiciels de diffusion à distance (Sunshine, Steam,
//! casques de réalité virtuelle…), puis le reprendre quand ils ont fini.
//!
//! Pendant une connexion, ces logiciels choisissent eux-mêmes la sortie audio,
//! et parfois le micro : les changer couperait le son de la personne connectée.
//! Une place est laissée en l'état (« tenue ») dans ces cas :
//!
//! - l'appareil du profil est repris plusieurs fois de suite aussitôt après
//!   Nostos : un autre logiciel y tient, quel qu'il soit ;
//! - un programme de diffusion connu se sert de l'appareil par défaut ;
//! - un logiciel de réalité virtuelle est ouvert et le son a changé de place ;
//! - l'appareil par défaut est de ceux qu'ajoutent ces logiciels.
//!
//! Ce dernier indice est faible : la plupart de ces appareils restent présents
//! en permanence, et Windows les choisit parfois tout seul, au démarrage ou
//! quand l'appareil habituel est éteint. Voir `Preuve`.
//!
//! La place est rendue au profil quand le son change de nouveau, ou quand plus
//! aucun de ces programmes n'est là. Comme `moteur`, ce fichier n'appelle jamais
//! Windows.

use std::time::{Duration, Instant};

use crate::profils::Place;

/// Un programme ouvert, ou qui se sert d'un appareil audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programme {
    pub numero: u32,
    /// Nom du fichier, en minuscules (« sunshine.exe »). Vide si Windows ne le dit pas.
    pub nom: String,
}

/// Débuts de noms des programmes qui envoient à distance le son de l'appareil dont ils se servent.
const DIFFUSEURS: &[&str] = &[
    "sunshine", // Sunshine, Apollo, Vibeshine, Vibepollo
    "parsecd",
    "rustdesk",
    "remoting_", // Bureau à distance Chrome
    "anydesk",
    "teamviewer",
    "srserver", // Splashtop
    "nxservice", // NoMachine
    "nvstreamer", // GeForce Experience
];

/// Programmes ouverts seulement pendant une séance de réalité virtuelle.
const REALITE_VIRTUELLE: &[&str] = &[
    "vrserver.exe", // SteamVR, donc aussi Steam Link pour casque, ALVR et les casques filaires
    "oculusdash.exe", // Quest Link et Air Link
    "virtualdesktop.server.exe",
];

/// Ce que vaut la présence d'un appareil de diffusion comme appareil par défaut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Preuve {
    /// Présent en permanence. Une diffusion se voit à ses programmes ; sans eux, il n'y en a pas.
    Programme,
    /// N'existe que pendant la connexion : sa présence suffit.
    Presence,
    /// Présent en permanence, et programmes mal connus : c'est une diffusion si
    /// le son y est parti alors que l'appareil du profil était là.
    Depart,
}

/// Morceaux de noms, en minuscules, des appareils que ces logiciels ajoutent.
/// Windows traduit le début du nom (« Haut-parleurs »), jamais cette partie.
const APPAREILS: &[(&str, Preuve)] = &[
    (STEAM, Preuve::Programme),
    ("oculus virtual audio", Preuve::Programme),
    ("virtual desktop audio", Preuve::Programme),
    ("sunshine virtual microphone", Preuve::Programme),
    ("mixed reality link", Preuve::Presence),
    ("parsec virtual audio", Preuve::Depart),
    ("pico streaming", Preuve::Depart),
    ("vive virtual audio", Preuve::Depart),
    ("splashtop virtual", Preuve::Depart),
    ("nomachine", Preuve::Depart),
    ("spacedesk", Preuve::Depart),
    ("teradici virtual", Preuve::Depart),
    ("nvidia virtual audio", Preuve::Depart),
    ("amd streaming audio", Preuve::Depart),
];
const STEAM: &str = "steam streaming";

/// Un changement constaté dans ce délai après une remise de Nostos vient d'un
/// logiciel : personne ne réagit aussi vite.
const AUSSITOT: Duration = Duration::from_millis(1500);
/// Au bout de tant de reprises, Nostos laisse la place.
const REPRISES: u32 = 3;
/// Au-delà, les reprises passées ne comptent plus.
const OUBLI: Duration = Duration::from_secs(30);
/// Certains logiciels ferment leur écoute un instant pour la rouvrir.
const SILENCE: Duration = Duration::from_secs(5);
/// Les programmes de réalité virtuelle redémarrent parfois en cours de séance.
const SILENCE_VR: Duration = Duration::from_secs(20);
/// Appareil connu, sans programme : la diffusion commence peut-être tout juste.
const SANS_PROGRAMME: Duration = Duration::from_secs(20);
/// Logiciel inconnu, sans programme visible : nouvel essai après ce délai, doublé
/// à chaque échec.
const ESSAI: Duration = Duration::from_secs(30);
const ESSAI_MAX: Duration = Duration::from_secs(600);
/// Le son a changé de place pendant la diffusion : le temps de savoir si elle se termine.
const DEPART: Duration = Duration::from_secs(3);
const SURVEILLANCE: Duration = Duration::from_secs(5);
const QUITTEE: Duration = Duration::from_secs(1);

/// Ce que Nostos doit faire d'une place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Avis {
    #[default]
    Rien,
    /// Tenue par un autre logiciel : ne pas y toucher.
    Tenue,
    /// Changée ou lâchée par un logiciel, pas par la personne : à remettre.
    Logiciel,
}

/// Ce que Windows annonce pour une place.
#[derive(Clone, Copy)]
pub struct Constat<'a> {
    /// Appareil par défaut : identifiant et nom.
    pub defaut: Option<(&'a str, &'a str)>,
    /// Appareil voulu par le profil, s'il est présent.
    pub cible: Option<&'a str>,
    /// La session Windows vient de s'ouvrir : Windows a pu choisir n'importe quoi.
    pub ouverture: bool,
}

/// Ce qui tourne sur le PC.
pub trait Regard {
    /// Programmes qui se servent de cet appareil.
    fn usage(&self, appareil: &str) -> Vec<Programme>;
    /// Tous les programmes ouverts.
    fn ouverts(&self) -> Vec<Programme>;
    /// Vrai matériel, malgré un nom d'appareil de diffusion.
    fn materiel(&self, appareil: &str) -> bool;
}

struct Tenue {
    appareil: String,
    /// `None` : logiciel inconnu, reconnu à ses reprises.
    preuve: Option<Preuve>,
    /// Le son est parti alors que l'appareil du profil était là.
    voulue: bool,
    /// Programmes de diffusion vus pendant la tenue.
    programmes: Vec<u32>,
    vr: bool,
    silence: Option<Instant>,
    depart: Option<Instant>,
}

#[derive(Default)]
struct Suivi {
    remise: Option<Instant>,
    reprises: u32,
    essais: u32,
    tenue: Option<Tenue>,
    /// L'appareil du profil était là au dernier examen.
    present: Option<bool>,
}

#[derive(Default)]
pub struct Diffusion {
    places: [Suivi; 4],
}

impl Diffusion {
    /// Nostos vient de remettre l'appareil du profil.
    pub fn remise(&mut self, place: Place, maintenant: Instant) {
        self.places[place.rang()].remise = Some(maintenant);
    }

    /// Demande expresse de la personne : tout est remis, diffusion ou pas.
    pub fn oublier(&mut self) {
        *self = Self::default();
    }

    pub fn tient(&self, place: Place) -> bool {
        self.places[place.rang()].tenue.is_some()
    }

    /// Quand réexaminer les places tenues : la fin d'une diffusion ne s'annonce pas toujours.
    pub fn prochain_examen(&self) -> Option<Duration> {
        self.places
            .iter()
            .filter(|s| s.present == Some(true))
            .filter_map(|s| s.tenue.as_ref())
            .map(|t| if t.depart.is_some() { QUITTEE } else { SURVEILLANCE })
            .min()
    }

    pub fn suivre(&mut self, place: Place, constat: Constat, regard: &dyn Regard, maintenant: Instant) -> Avis {
        let s = &mut self.places[place.rang()];
        let etait_absent = s.present.replace(constat.cible.is_some()) == Some(false);
        let Some((defaut, nom)) = constat.defaut.filter(|(id, _)| constat.cible != Some(id)) else {
            // En place, ou plus rien par défaut.
            let tenait = s.tenue.take().is_some();
            if s.remise.is_none_or(|t| maintenant.saturating_duration_since(t) > OUBLI) {
                *s = Suivi { present: s.present, ..Default::default() };
            }
            return if tenait && constat.defaut.is_none() { Avis::Logiciel } else { Avis::Rien };
        };
        let usage = regard.usage(defaut);
        let vr: Vec<u32> = numeros(regard.ouverts().iter().filter(|p| REALITE_VIRTUELLE.contains(&p.nom.as_str())));

        if s.tenue.as_ref().is_some_and(|t| t.appareil == defaut) {
            return s.toujours_tenue(nom, &usage, &vr, maintenant);
        }

        let preuve = APPAREILS
            .iter()
            .find(|(morceau, _)| nom.to_lowercase().contains(morceau))
            // Il est arrivé que Windows donne le nom de l'appareil de Steam à de vraies enceintes.
            .filter(|(morceau, _)| *morceau != STEAM || !regard.materiel(defaut))
            .map(|(_, preuve)| *preuve);
        let mut programmes = numeros(usage.iter().filter(|p| diffuse(p, nom)));
        // Le son est parti alors que l'appareil du profil était là ; sinon, Windows s'est rabattu
        // sur ce qu'il trouvait.
        let voulue = constat.cible.is_some() && !etait_absent && !constat.ouverture;
        // Un casque relié par câble est un vrai appareil : seul son départ le distingue.
        let en_vr = !vr.is_empty() && (preuve.is_some() || voulue);
        if en_vr {
            programmes.extend(&vr);
        }
        let presence = match preuve {
            Some(Preuve::Presence) => true,
            Some(_) => !constat.ouverture,
            None => false,
        };
        if !programmes.is_empty() || presence {
            let silence = programmes.is_empty().then_some(maintenant);
            let preuve = Some(preuve.unwrap_or(Preuve::Programme));
            s.tenue = Some(Tenue { appareil: defaut.into(), preuve, voulue, programmes, vr: en_vr, silence, depart: None });
            return Avis::Tenue;
        }

        if let Some(t) = &mut s.tenue {
            // L'appareil tenu vient d'être quitté : fin de la diffusion, ou choix fait à la main ?
            let encore = regard.usage(&t.appareil).iter().any(|p| t.programmes.contains(&p.numero));
            let debut = *t.depart.get_or_insert(maintenant);
            if encore && maintenant.saturating_duration_since(debut) < DEPART {
                return Avis::Tenue;
            }
            *s = Suivi { present: s.present, ..Default::default() };
            return if encore { Avis::Rien } else { Avis::Logiciel };
        }

        let Some(remise) = s.remise else { return Avis::Rien };
        let ecoule = maintenant.saturating_duration_since(remise);
        if ecoule > AUSSITOT {
            if ecoule > OUBLI {
                *s = Suivi { present: s.present, ..Default::default() };
            }
            return Avis::Rien;
        }
        s.reprises += 1;
        if s.reprises < REPRISES {
            return Avis::Logiciel;
        }
        let programmes = numeros(usage.iter());
        let silence = programmes.is_empty().then_some(maintenant);
        s.tenue =
            Some(Tenue { appareil: defaut.into(), preuve: None, voulue, programmes, vr: false, silence, depart: None });
        Avis::Tenue
    }
}

impl Suivi {
    /// Le son n'a pas bougé : quelqu'un s'en sert-il encore ?
    fn toujours_tenue(&mut self, nom: &str, usage: &[Programme], vr: &[u32], maintenant: Instant) -> Avis {
        let Some(t) = &mut self.tenue else { return Avis::Rien };
        t.depart = None;
        let mut presents = numeros(usage.iter());
        if t.vr || t.preuve.is_some() {
            presents.extend(vr);
            t.vr |= !vr.is_empty();
        }
        let connus = numeros(usage.iter().filter(|p| diffuse(p, nom)));
        for n in connus.iter().chain(if t.vr { vr } else { &[] }) {
            if !t.programmes.contains(n) {
                t.programmes.push(*n);
            }
        }
        if presents.iter().any(|n| t.programmes.contains(n)) {
            t.silence = None;
            return Avis::Tenue;
        }
        let patience = match t.preuve {
            _ if t.vr => SILENCE_VR,
            _ if !t.programmes.is_empty() => SILENCE,
            Some(Preuve::Presence) => return Avis::Tenue,
            Some(Preuve::Depart) if t.voulue => return Avis::Tenue,
            Some(_) => SANS_PROGRAMME,
            None => ESSAI,
        };
        // Reprise après un premier essai : les suivants sont de plus en plus rares.
        let patience = match self.essais {
            0 => patience,
            n => patience.max(ESSAI.saturating_mul(1 << n.min(8)).min(ESSAI_MAX)),
        };
        let debut = *t.silence.get_or_insert(maintenant);
        // Sans l'appareil du profil, il n'y a rien à remettre : l'attente continue de compter.
        if self.present != Some(true) || maintenant.saturating_duration_since(debut) < patience {
            return Avis::Tenue;
        }
        self.tenue = None;
        self.essais += 1;
        // Une seule reprise suffira à laisser la place de nouveau.
        self.reprises = REPRISES - 1;
        Avis::Logiciel
    }
}

fn numeros<'a>(programmes: impl Iterator<Item = &'a Programme>) -> Vec<u32> {
    programmes.map(|p| p.numero).collect()
}

/// Ce programme, qui se sert de l'appareil, en envoie-t-il le son à distance ?
/// Steam joue aussi ses propres sons : il ne compte que sur ses appareils.
fn diffuse(programme: &Programme, appareil: &str) -> bool {
    DIFFUSEURS.iter().any(|d| programme.nom.starts_with(d))
        || (programme.nom == "steam.exe" && appareil.to_lowercase().contains(STEAM))
}

/// Programmes qui se servent d'un micro. Un logiciel de diffusion ne se sert pas
/// lui-même du micro virtuel qu'il ajoute : il joue la voix dedans, et c'est son
/// écoute d'une sortie qui prouve la connexion.
pub fn usage_d_un_micro<'a>(
    micro: &str,
    mut usage: Vec<Programme>,
    sorties: impl Iterator<Item = (&'a str, Vec<Programme>)>,
) -> Vec<Programme> {
    let nom = micro.to_lowercase();
    if APPAREILS.iter().any(|(morceau, _)| nom.contains(morceau)) {
        for (sortie, programmes) in sorties {
            usage.extend(programmes.into_iter().filter(|p| diffuse(p, sortie)));
        }
    }
    usage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moteur::{Moteur, Motif, Vue};
    use crate::profils::{Appareil, Profil};

    /// Un PC inventé : la console du profil, d'autres sorties, et les programmes
    /// qui tournent (`usage` : ceux qui se servent d'un appareil).
    struct Pc {
        moteur: Moteur,
        diffusion: Diffusion,
        profil: Profil,
        console: bool,
        ouverture: bool,
        defaut: String,
        usage: Vec<(&'static str, Programme)>,
        ouverts: Vec<Programme>,
        maintenant: Instant,
        remises: u32,
    }

    impl Regard for Pc {
        fn usage(&self, appareil: &str) -> Vec<Programme> {
            self.usage.iter().filter(|(a, _)| *a == appareil).map(|(_, p)| p.clone()).collect()
        }
        fn ouverts(&self) -> Vec<Programme> {
            self.ouverts.clone()
        }
        fn materiel(&self, appareil: &str) -> bool {
            appareil == "enceintes"
        }
    }

    fn app(id: &str, nom: &str) -> Appareil {
        Appareil { id: id.into(), nom: nom.into() }
    }

    impl Pc {
        fn neuf(force: bool) -> Pc {
            Pc {
                moteur: Moteur::default(),
                diffusion: Diffusion::default(),
                profil: Profil { nom: "Bureau".into(), sortie: Some(app("console", "Console")), force, ..Default::default() },
                console: true,
                ouverture: false,
                defaut: "console".into(),
                usage: Vec::new(),
                ouverts: Vec::new(),
                maintenant: Instant::now(),
                remises: 0,
            }
        }

        fn ecoute(&mut self, appareil: &'static str, numero: u32, nom: &str) {
            self.usage.push((appareil, Programme { numero, nom: nom.into() }));
        }

        fn ouvrir(&mut self, numero: u32, nom: &str) {
            self.ouverts.push(Programme { numero, nom: nom.into() });
        }

        /// Le son change de place, et Windows prévient.
        fn passer_sur(&mut self, appareil: &str, motif: Motif) -> Avis {
            self.defaut = appareil.into();
            self.examiner(motif)
        }

        fn examiner(&mut self, motif: Motif) -> Avis {
            let mut sorties = vec![
                app("casque", "Casque (USB)"),
                app("ecran", "Écran (NVIDIA)"),
                app("steam", "Haut-parleurs (Steam Streaming Speakers)"),
                app("quest", "Casque (Oculus Virtual Audio Device)"),
                app("mrlink", "Casque (Mixed Reality Link Audio Device)"),
                app("pico", "Speakers (Pico Streaming Speaker)"),
                app("index", "INDEX HMD (NVIDIA High Definition Audio)"),
                app("enceintes", "Haut-parleurs (Steam Streaming Speakers)"),
                app("inconnu", "Speakers (Mystery Cast)"),
            ];
            if self.console {
                sorties.push(app("console", "Console"));
            }
            let vue = Vue { sorties, defauts: [Some(self.defaut.clone()), None, None, None], ..Default::default() };
            let constat = Constat {
                defaut: vue.defaut(Place::Sortie),
                cible: self.console.then_some("console"),
                ouverture: self.ouverture,
            };
            let mut diffusion = std::mem::take(&mut self.diffusion);
            let avis = diffusion.suivre(Place::Sortie, constat, &*self, self.maintenant);
            self.diffusion = diffusion;
            let decision = self.moteur.examiner(&self.profil, &vue, motif, &[avis, Avis::Rien, Avis::Rien, Avis::Rien]);
            for a in decision.actions {
                self.defaut = a.id;
                self.diffusion.remise(Place::Sortie, self.maintenant);
                self.remises += 1;
            }
            avis
        }

        fn attendre(&mut self, millis: u64) {
            self.maintenant += Duration::from_millis(millis);
        }

        /// Laisse passer le temps comme le fait l'icône : un examen à chaque échéance.
        fn laisser_passer(&mut self, secondes: u64) {
            let fin = self.maintenant + Duration::from_secs(secondes);
            while let Some(delai) = self.diffusion.prochain_examen() {
                if self.maintenant + delai > fin {
                    break;
                }
                self.maintenant += delai;
                self.examiner(Motif::Branchement);
            }
            self.maintenant = fin;
        }
    }

    #[test]
    fn un_logiciel_connu_n_est_jamais_derange() {
        for force in [false, true] {
            let mut pc = Pc::neuf(force);
            pc.examiner(Motif::Appliquer);
            pc.defaut = "steam".into();
            pc.ecoute("steam", 7, "sunshine.exe");
            assert_eq!(pc.examiner(Motif::Changement), Avis::Tenue);
            pc.laisser_passer(3600);
            assert_eq!((pc.remises, pc.defaut.as_str()), (0, "steam"), "forcé : {force}");
        }
    }

    /// Le cas vécu : console éteinte au début de la connexion, allumée pendant.
    #[test]
    fn la_console_allumee_pendant_la_diffusion_est_remise_a_la_fin() {
        let mut pc = Pc::neuf(false);
        pc.console = false;
        pc.defaut = "steam".into();
        pc.ecoute("steam", 7, "sunshine.exe");
        pc.examiner(Motif::Appliquer);
        pc.console = true;
        assert_eq!(pc.examiner(Motif::Branchement), Avis::Tenue);
        pc.laisser_passer(600);
        assert_eq!(pc.remises, 0);
        // Fin : le logiciel remet la sortie trouvée à son arrivée, pas celle du profil.
        pc.usage.clear();
        pc.defaut = "ecran".into();
        assert_eq!(pc.examiner(Motif::Changement), Avis::Logiciel);
        assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
    }

    #[test]
    fn une_diffusion_finie_sans_rien_remettre_est_vue_aussi() {
        let mut pc = Pc::neuf(false);
        pc.defaut = "steam".into();
        pc.ecoute("steam", 7, "sunshine.exe");
        pc.examiner(Motif::Changement);
        pc.laisser_passer(60);
        pc.usage.clear();
        // Une coupure d'un instant ne compte pas.
        pc.laisser_passer(5);
        assert_eq!(pc.remises, 0);
        pc.laisser_passer(10);
        assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
        assert_eq!(pc.diffusion.prochain_examen(), None);
    }

    #[test]
    fn un_reste_de_connexion_apres_un_redemarrage_est_efface() {
        let mut pc = Pc::neuf(false);
        pc.defaut = "steam".into();
        assert_eq!(pc.examiner(Motif::Appliquer), Avis::Tenue);
        pc.laisser_passer(30);
        assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
    }

    #[test]
    fn un_logiciel_inconnu_qui_insiste_garde_le_son() {
        for force in [false, true] {
            let mut pc = Pc::neuf(force);
            pc.examiner(Motif::Appliquer);
            pc.ecoute("inconnu", 9, "mystere.exe");
            pc.defaut = "inconnu".into();
            // Vu au moment d'un branchement : Nostos remet, le logiciel reprend.
            for _ in 0..10 {
                pc.examiner(Motif::Branchement);
                pc.defaut = "inconnu".into();
                pc.attendre(700);
            }
            assert_eq!(pc.remises, 3, "forcé : {force}");
            pc.laisser_passer(3600);
            assert_eq!(pc.remises, 3);
            // Il s'arrête : le profil revient.
            pc.usage.clear();
            pc.defaut = "ecran".into();
            pc.examiner(Motif::Changement);
            assert_eq!((pc.remises, pc.defaut.as_str()), (4, "console"));
        }
    }

    #[test]
    fn sans_ecoute_visible_les_essais_s_espacent() {
        let mut pc = Pc::neuf(false);
        pc.defaut = "inconnu".into();
        for _ in 0..4 {
            pc.examiner(Motif::Branchement);
            pc.defaut = "inconnu".into();
            pc.attendre(700);
        }
        assert_eq!(pc.remises, 3);
        // Une heure avec un logiciel qui reprend toujours la sortie.
        let fin = pc.maintenant + Duration::from_secs(3600);
        while pc.maintenant < fin {
            let avant = pc.remises;
            pc.attendre(5000);
            pc.examiner(Motif::Branchement);
            if pc.remises > avant {
                pc.defaut = "inconnu".into();
                pc.attendre(700);
                assert_eq!(pc.examiner(Motif::Branchement), Avis::Tenue);
            }
        }
        assert!((5..=12).contains(&(pc.remises - 3)), "{} essais en une heure", pc.remises - 3);
    }

    #[test]
    fn un_choix_a_la_main_reste_un_choix() {
        let mut pc = Pc::neuf(false);
        pc.examiner(Motif::Appliquer);
        pc.defaut = "casque".into();
        assert_eq!(pc.examiner(Motif::Changement), Avis::Rien);
        assert_eq!((pc.remises, pc.defaut.as_str()), (0, "casque"));
        // Remis par Nostos après un branchement, puis choisi de nouveau quelques secondes plus tard.
        pc.examiner(Motif::Appliquer);
        assert_eq!(pc.defaut, "console");
        pc.attendre(4000);
        pc.defaut = "casque".into();
        assert_eq!(pc.examiner(Motif::Changement), Avis::Rien);
        assert_eq!(pc.defaut, "casque");
    }

    #[test]
    fn un_choix_a_la_main_pendant_une_diffusion_est_respecte() {
        let mut pc = Pc::neuf(false);
        pc.defaut = "steam".into();
        pc.ecoute("steam", 7, "sunshine.exe");
        pc.examiner(Motif::Changement);
        // La sortie change, mais la diffusion continue.
        pc.defaut = "casque".into();
        assert_eq!(pc.examiner(Motif::Changement), Avis::Tenue);
        pc.attendre(3000);
        assert_eq!(pc.examiner(Motif::Changement), Avis::Rien);
        assert_eq!((pc.remises, pc.defaut.as_str()), (0, "casque"));
    }

    #[test]
    fn un_choix_fait_avant_la_diffusion_est_retrouve_apres() {
        let mut pc = Pc::neuf(false);
        pc.examiner(Motif::Appliquer);
        pc.defaut = "casque".into();
        pc.examiner(Motif::Changement);
        pc.defaut = "steam".into();
        pc.ecoute("steam", 7, "sunshine.exe");
        pc.examiner(Motif::Changement);
        pc.usage.clear();
        pc.defaut = "ecran".into();
        pc.examiner(Motif::Changement);
        assert_eq!(pc.defaut, "casque");
    }

    #[test]
    fn rien_a_surveiller_tant_que_l_appareil_du_profil_manque() {
        let mut pc = Pc::neuf(false);
        pc.console = false;
        pc.defaut = "steam".into();
        pc.examiner(Motif::Appliquer);
        assert_eq!(pc.diffusion.prochain_examen(), None);
        pc.attendre(60_000);
        pc.console = true;
        pc.examiner(Motif::Branchement);
        assert_eq!(pc.defaut, "console");
    }
    /// Relevé dans les journaux d'un vrai PC : le logiciel Meta installé, casque
    /// éteint, Windows met l'appareil du Quest par défaut à chaque démarrage.
    #[test]
    fn l_appareil_du_quest_sans_casque_n_est_pas_une_diffusion() {
        let mut pc = Pc::neuf(false);
        pc.ouverture = true;
        pc.passer_sur("quest", Motif::Appliquer);
        assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));

        // Console éteinte un moment : Windows se rabat dessus. À son retour, rien à attendre.
        pc.ouverture = false;
        pc.console = false;
        pc.passer_sur("quest", Motif::Branchement);
        pc.attendre(120_000);
        pc.console = true;
        pc.examiner(Motif::Branchement);
        assert_eq!((pc.remises, pc.defaut.as_str()), (2, "console"));
    }

    #[test]
    fn quest_link_garde_le_son_puis_ne_le_rend_pas() {
        for force in [false, true] {
            let mut pc = Pc::neuf(force);
            pc.examiner(Motif::Appliquer);
            // Le son part avant que le tableau de bord du casque soit ouvert.
            assert_eq!(pc.passer_sur("quest", Motif::Changement), Avis::Tenue);
            pc.laisser_passer(10);
            pc.ouvrir(5, "oculusdash.exe");
            pc.laisser_passer(3600);
            // Le tableau de bord redémarre en cours de séance.
            pc.ouverts.clear();
            pc.laisser_passer(10);
            pc.ouvrir(6, "oculusdash.exe");
            pc.laisser_passer(600);
            assert_eq!((pc.remises, pc.defaut.as_str()), (0, "quest"), "forcé : {force}");
            // Casque retiré : Quest Link laisse le son sur son appareil.
            pc.ouverts.clear();
            pc.laisser_passer(40);
            assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"), "forcé : {force}");
        }
    }

    /// Casque relié par câble : un vrai appareil, qui arrive avec SteamVR.
    #[test]
    fn steamvr_garde_le_son_d_un_casque_filaire() {
        for motif in [Motif::Branchement, Motif::Changement] {
            let mut pc = Pc::neuf(true);
            pc.examiner(Motif::Appliquer);
            pc.ouvrir(3, "vrserver.exe");
            assert_eq!(pc.passer_sur("index", motif), Avis::Tenue);
            pc.laisser_passer(3600);
            assert_eq!(pc.remises, 0);
            // SteamVR remet la sortie d'avant, puis se ferme.
            pc.passer_sur("ecran", Motif::Changement);
            pc.ouverts.clear();
            pc.laisser_passer(40);
            assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
        }
    }

    #[test]
    fn steamvr_ouvert_n_empeche_pas_le_retour_de_la_console() {
        let mut pc = Pc::neuf(false);
        pc.ouvrir(3, "vrserver.exe");
        pc.console = false;
        pc.passer_sur("ecran", Motif::Branchement);
        pc.console = true;
        pc.examiner(Motif::Branchement);
        assert_eq!(pc.defaut, "console");
    }

    /// Cet appareil n'apparaît qu'à la connexion, comme un écran qu'on branche.
    #[test]
    fn mixed_reality_link_n_est_pas_un_ecran_branche() {
        for (force, console) in [(false, true), (true, true), (false, false)] {
            let mut pc = Pc::neuf(force);
            pc.console = console;
            pc.examiner(Motif::Appliquer);
            assert_eq!(pc.passer_sur("mrlink", Motif::Branchement), Avis::Tenue);
            pc.console = true;
            pc.examiner(Motif::Branchement);
            pc.laisser_passer(7200);
            assert_eq!(pc.remises, 0);
            pc.passer_sur("ecran", Motif::Branchement);
            assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
        }
    }

    /// Ces logiciels envoient la sortie par défaut, quelle qu'elle soit.
    #[test]
    fn la_sortie_ecoutee_a_distance_ne_change_pas_en_pleine_connexion() {
        for nom in ["parsecd.exe", "rustdesk.exe", "remoting_desktop.exe", "anydesk.exe", "teamviewer_service.exe"] {
            let mut pc = Pc::neuf(true);
            pc.console = false;
            pc.ecoute("ecran", 4, nom);
            pc.passer_sur("ecran", Motif::Branchement);
            pc.console = true;
            assert_eq!(pc.examiner(Motif::Branchement), Avis::Tenue, "{nom}");
            pc.laisser_passer(1800);
            assert_eq!(pc.remises, 0, "{nom}");
            pc.usage.clear();
            pc.laisser_passer(15);
            assert_eq!(pc.defaut, "console", "{nom}");
        }
    }

    #[test]
    fn un_programme_ordinaire_ne_retient_rien() {
        let mut pc = Pc::neuf(false);
        for nom in ["discord.exe", "obs64.exe", "steam.exe", "spotify.exe"] {
            pc.ecoute("ecran", 8, nom);
        }
        pc.passer_sur("ecran", Motif::Branchement);
        assert_eq!((pc.remises, pc.defaut.as_str()), (1, "console"));
        // De vraies enceintes qui portent le nom de l'appareil de Steam.
        pc.passer_sur("enceintes", Motif::Branchement);
        assert_eq!(pc.defaut, "console");
    }

    /// Appareil toujours présent, programme inconnu : seul le départ du son renseigne.
    #[test]
    fn un_appareil_mal_connu_est_juge_a_son_depart() {
        let mut pc = Pc::neuf(false);
        pc.examiner(Motif::Appliquer);
        pc.passer_sur("pico", Motif::Changement);
        pc.laisser_passer(7200);
        assert_eq!((pc.remises, pc.defaut.as_str()), (0, "pico"));

        let mut pc = Pc::neuf(false);
        pc.console = false;
        pc.passer_sur("pico", Motif::Branchement);
        pc.attendre(60_000);
        pc.console = true;
        pc.examiner(Motif::Branchement);
        assert_eq!(pc.defaut, "console");
    }

    #[test]
    fn un_micro_virtuel_est_juge_a_l_ecoute_d_une_sortie() {
        let sunshine = Programme { numero: 7, nom: "sunshine.exe".into() };
        let jeu = Programme { numero: 8, nom: "jeu.exe".into() };
        let sorties = || [("Haut-parleurs (Steam Streaming Speakers)", vec![sunshine.clone(), jeu.clone()])].into_iter();
        let vus = usage_d_un_micro("Microphone (Steam Streaming Microphone)", vec![], sorties());
        assert_eq!(vus, vec![sunshine.clone()]);
        assert!(usage_d_un_micro("Microphone (Console)", vec![], sorties()).is_empty());
    }
}
