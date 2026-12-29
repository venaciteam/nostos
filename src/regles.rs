//! Les règles par logiciel : quel logiciel va vers quelle sortie, avec quel
//! micro. Comme `moteur`, ce fichier n'appelle jamais Windows : il dit ce qu'il
//! faut poser ou retirer.
//!
//! Windows sait déjà garder un appareil pour un logiciel, mais il le retient par
//! l'identifiant de l'appareil et le chemin complet du programme. Il le perd donc
//! quand l'appareil change d'identifiant, ou quand une mise à jour range le
//! logiciel dans un autre dossier (« app-1.0.9264 » puis « app-1.0.9275 »).
//! Nostos retrouve l'appareil par son nom et le logiciel malgré son numéro de
//! version, puis repose le réglage.
//!
//! Nostos retient ce qu'il a posé (`Affectations`) : il ne retire jamais un
//! réglage fait dans Windows pour un logiciel qui n'a pas de règle.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::moteur::{Motif, Vue, trouver};
use crate::profils::{self, Appareil, Regle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sens {
    Sortie,
    Micro,
}

impl Sens {
    pub const TOUS: [Sens; 2] = [Sens::Sortie, Sens::Micro];

    fn presents(self, vue: &Vue) -> &[Appareil] {
        match self {
            Sens::Sortie => &vue.sorties,
            Sens::Micro => &vue.entrees,
        }
    }
}

/// Un programme qui se sert du son, dans un sens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub numero: u32,
    pub chemin: String,
    pub sens: Sens,
    /// Appareil que Windows lui garde. Vide aussi quand cet appareil est absent.
    pub actuel: Option<String>,
}

/// Un appareil gardé par Windows pour un logiciel, à la demande de Nostos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pose {
    pub chemin: String,
    pub sens: Sens,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Geste {
    Poser {
        numero: u32,
        pose: Pose,
        /// Le même réglage avait déjà été posé : quelqu'un l'a changé depuis.
        reprise: bool,
    },
    /// Le logiciel est ouvert : il revient à l'appareil par défaut.
    Retirer { numero: u32, pose: Pose },
    /// Changé depuis dans Windows : ce choix n'est plus celui de Nostos, il n'y touche plus.
    Oublier { pose: Pose },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Affectations {
    poses: Vec<Pose>,
}

impl Affectations {
    pub fn est_vide(&self) -> bool {
        self.poses.is_empty()
    }

    pub fn poses(&self) -> &[Pose] {
        &self.poses
    }

    fn posee(&self, chemin: &str, sens: Sens) -> Option<&Pose> {
        self.poses.iter().find(|p| p.sens == sens && memes(&p.chemin, chemin))
    }

    pub fn noter(&mut self, pose: Pose) {
        self.retirer(&pose);
        self.poses.push(pose);
    }

    pub fn retirer(&mut self, pose: &Pose) {
        self.poses.retain(|p| p.sens != pose.sens || !memes(&p.chemin, &pose.chemin));
    }

    /// Ce qu'il faut changer dans Windows. `force` : mode forcé du profil.
    pub fn examiner(&self, regles: &[Regle], force: bool, vue: &Vue, usages: &[Usage], motif: Motif) -> Vec<Geste> {
        let mut gestes = Vec::new();
        for u in usages {
            let posee = self.posee(&u.chemin, u.sens);
            let Some(voulu) = regle_de(regles, &u.chemin).and_then(|r| r.appareil(u.sens)) else {
                // Plus de règle : seul ce que Nostos a posé est retiré.
                if let Some(p) = posee {
                    // Changé depuis dans Windows : ce choix n'est plus le sien.
                    let a_la_main = u.actuel.as_ref().is_some_and(|id| *id != p.id);
                    if a_la_main {
                        gestes.push(Geste::Oublier { pose: p.clone() });
                    } else {
                        gestes.push(Geste::Retirer { numero: u.numero, pose: p.clone() });
                    }
                }
                continue;
            };
            // Appareil absent : Windows prend celui par défaut et reviendra tout seul.
            let Some(cible) = trouver(voulu, u.sens.presents(vue)) else { continue };
            if u.actuel.as_ref() == Some(&cible) {
                continue;
            }
            let reprise = posee.is_some_and(|p| p.id == cible);
            // Même logiciel, même appareil, et pourtant changé depuis Nostos : c'est la personne, y
            // compris quand elle choisit « Par défaut » (rien n'est alors gardé). Ce que Windows perd
            // tout seul se voit autrement : un autre chemin, un autre identifiant, un branchement.
            let a_la_main = reprise && motif == Motif::Changement;
            if a_la_main && !force {
                continue;
            }
            let pose = Pose { chemin: u.chemin.clone(), sens: u.sens, id: cible };
            gestes.push(Geste::Poser { numero: u.numero, pose, reprise });
        }
        // Un logiciel fermé ne se règle pas : Windows refuse, et garde en mémoire ce qu'il avait,
        // même effacé du registre. Sa pose reste donc notée, et tout se remet en ordre dès qu'il
        // se sert du son.
        gestes
    }

    pub fn lire() -> Affectations {
        let poses: Vec<Pose> = std::fs::read(fichier()).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
        // Logiciels désinstallés, ou anciennes versions : plus rien à retirer.
        Affectations { poses: poses.into_iter().filter(|p| Path::new(&p.chemin).exists()).collect() }
    }

    pub fn enregistrer(&self) -> std::io::Result<()> {
        profils::ecrire(&fichier(), &serde_json::to_vec_pretty(&self.poses)?)
    }
}

fn fichier() -> PathBuf {
    profils::dossier().join("affectations.json")
}

/// La règle qui vaut pour un programme : celle du logiciel d'abord, sinon celle
/// du dossier le plus proche.
pub fn regle_de<'a>(regles: &'a [Regle], chemin: &str) -> Option<&'a Regle> {
    let logiciels = || regles.iter().filter(|r| !r.dossier);
    logiciels().find(|r| memes(&r.chemin, chemin)).or_else(|| logiciels().find(|r| meme_logiciel(&r.chemin, chemin))).or_else(
        || {
            regles
                .iter()
                .filter(|r| r.dossier && dans(&r.chemin, chemin))
                .max_by_key(|r| r.chemin.trim_end_matches('\\').len())
        },
    )
}

/// Vrai si une règle vise déjà exactement cela.
pub fn deja_la(regles: &[Regle], chemin: &str, dossier: bool) -> bool {
    regles.iter().any(|r| {
        r.dossier == dossier
            && if dossier {
                memes(r.chemin.trim_end_matches('\\'), chemin.trim_end_matches('\\'))
            } else {
                meme_logiciel(&r.chemin, chemin)
            }
    })
}

/// Windows ne distingue pas les majuscules dans les chemins.
fn memes(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.to_lowercase() == b.to_lowercase()
}

fn dans(dossier: &str, chemin: &str) -> bool {
    let dossier = format!("{}\\", dossier.trim_end_matches('\\')).to_lowercase();
    dossier.len() > 1 && chemin.to_lowercase().starts_with(&dossier)
}

/// Même logiciel, même s'il a changé de version ou de lettre de disque.
fn meme_logiciel(a: &str, b: &str) -> bool {
    stable(a) == stable(b)
}

/// Chemin sans la lettre du disque, et sans les numéros de version des dossiers.
fn stable(chemin: &str) -> String {
    let chemin = chemin.to_lowercase();
    let chemin = match chemin.split_once(':') {
        Some((lettre, suite)) if lettre.len() == 1 => suite,
        _ => &chemin,
    };
    let mut morceaux: Vec<String> = chemin.split('\\').map(str::to_string).collect();
    let fichier = morceaux.pop().unwrap_or_default();
    let mut s: String = morceaux.iter().map(|m| sans_version(m) + "\\").collect();
    s.push_str(&fichier);
    s
}

/// « app-1.0.9275 » → « app-* ». Un nombre seul (« Portal 2 ») n'est pas une version.
fn sans_version(nom: &str) -> String {
    let mut s = String::new();
    let mut reste = nom;
    while let Some(debut) = reste.find(|c: char| c.is_ascii_digit()) {
        s.push_str(&reste[..debut]);
        let suite = &reste[debut..];
        let fin = suite.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(suite.len());
        let nombre = suite[..fin].trim_end_matches('.');
        if nombre.contains('.') { s.push('*') } else { s.push_str(nombre) }
        reste = &suite[nombre.len()..];
    }
    s.push_str(reste);
    s
}

/// Nom à afficher pour un logiciel : le dossier du jeu dans une bibliothèque
/// Steam (les jeux décrivent mal leur programme), sinon la description donnée
/// par le programme, sinon le nom de son fichier.
pub fn nom_du_logiciel(chemin: &str, description: Option<String>) -> String {
    let bas = chemin.to_lowercase();
    const STEAM: &str = "\\steamapps\\common\\";
    if bas.len() == chemin.len()
        && let Some(i) = bas.find(STEAM)
        && let Some((jeu, _)) = chemin.get(i + STEAM.len()..).and_then(|s| s.split_once('\\'))
    {
        return jeu.to_string();
    }
    description
        .map(|d| d.trim().to_string())
        // Description laissée par défaut dans beaucoup de jeux.
        .filter(|d| !d.is_empty() && d != "BootstrapPackagedGame")
        .unwrap_or_else(|| Path::new(chemin).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| chemin.into()))
}

pub fn nom_du_dossier(chemin: &str) -> String {
    Path::new(chemin).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| chemin.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISCORD: &str = r"C:\Users\A\AppData\Local\Discord\app-1.0.9264\Discord.exe";
    const DISCORD_NEUF: &str = r"C:\Users\A\AppData\Local\Discord\app-1.0.9275\Discord.exe";
    const JEU: &str = r"D:\SteamLibrary\steamapps\common\Portal 2\portal2.exe";

    fn app(id: &str) -> Appareil {
        Appareil { id: id.into(), nom: format!("Appareil {id}") }
    }

    fn vue(sorties: &[&str]) -> Vue {
        Vue { sorties: sorties.iter().map(|i| app(i)).collect(), entrees: vec![app("m")], ..Default::default() }
    }

    fn regle(chemin: &str, sortie: &str) -> Regle {
        Regle { nom: "R".into(), chemin: chemin.into(), dossier: false, sortie: Some(app(sortie)), micro: None }
    }

    fn dossier(chemin: &str, sortie: &str) -> Regle {
        Regle { dossier: true, ..regle(chemin, sortie) }
    }

    fn usage(chemin: &str, actuel: Option<&str>) -> Usage {
        Usage { numero: 7, chemin: chemin.into(), sens: Sens::Sortie, actuel: actuel.map(Into::into) }
    }

    fn pose(chemin: &str, id: &str) -> Pose {
        Pose { chemin: chemin.into(), sens: Sens::Sortie, id: id.into() }
    }

    fn avec(poses: &[Pose]) -> Affectations {
        Affectations { poses: poses.to_vec() }
    }

    fn poser(chemin: &str, id: &str, reprise: bool) -> Vec<Geste> {
        vec![Geste::Poser { numero: 7, pose: pose(chemin, id), reprise }]
    }

    #[test]
    fn regle_posee_une_fois() {
        let (r, v) = ([regle(JEU, "jeu")], vue(&["jeu", "chat"]));
        let a = Affectations::default();
        assert_eq!(a.examiner(&r, false, &v, &[usage(JEU, None)], Motif::Changement), poser(JEU, "jeu", false));
        assert!(a.examiner(&r, false, &v, &[usage(JEU, Some("jeu"))], Motif::Changement).is_empty());
        // Un réglage fait dans Windows avant la règle : la règle passe devant.
        assert_eq!(a.examiner(&r, false, &v, &[usage(JEU, Some("chat"))], Motif::Changement), poser(JEU, "jeu", false));
    }

    #[test]
    fn logiciel_mis_a_jour_dans_un_autre_dossier() {
        let (r, v) = ([regle(DISCORD, "chat")], vue(&["chat"]));
        let a = avec(&[pose(DISCORD, "chat")]);
        assert_eq!(a.examiner(&r, false, &v, &[usage(DISCORD_NEUF, None)], Motif::Changement), poser(DISCORD_NEUF, "chat", false));
    }

    #[test]
    fn appareil_revenu_avec_un_autre_identifiant() {
        let r = [regle(JEU, "ancien")];
        let v = Vue { sorties: vec![Appareil { id: "neuf".into(), nom: "Appareil ancien".into() }], ..Default::default() };
        let a = avec(&[pose(JEU, "ancien")]);
        assert_eq!(a.examiner(&r, false, &v, &[usage(JEU, None)], Motif::Changement), poser(JEU, "neuf", false));
    }

    #[test]
    fn appareil_absent_rien_ne_bouge() {
        let (r, v) = ([regle(JEU, "jeu")], vue(&["chat"]));
        let a = avec(&[pose(JEU, "jeu")]);
        for motif in [Motif::Appliquer, Motif::Branchement, Motif::Changement] {
            assert!(a.examiner(&r, true, &v, &[usage(JEU, None)], motif).is_empty());
            assert!(a.examiner(&r, true, &v, &[], motif).is_empty());
        }
    }

    #[test]
    fn changement_fait_a_la_main() {
        let (r, v) = ([regle(JEU, "jeu")], vue(&["jeu", "chat"]));
        let a = avec(&[pose(JEU, "jeu")]);
        let u = [usage(JEU, Some("chat"))];
        assert!(a.examiner(&r, false, &v, &u, Motif::Changement).is_empty());
        assert_eq!(a.examiner(&r, true, &v, &u, Motif::Changement), poser(JEU, "jeu", true));
        assert_eq!(a.examiner(&r, false, &v, &u, Motif::Appliquer), poser(JEU, "jeu", true));
        assert_eq!(a.examiner(&r, false, &v, &u, Motif::Branchement), poser(JEU, "jeu", true));
        // « Par défaut » choisi dans le mélangeur de Windows : respecté aussi.
        let u = [usage(JEU, None)];
        assert!(a.examiner(&r, false, &v, &u, Motif::Changement).is_empty());
        assert_eq!(a.examiner(&r, true, &v, &u, Motif::Changement), poser(JEU, "jeu", true));
        assert_eq!(a.examiner(&r, false, &v, &u, Motif::Branchement), poser(JEU, "jeu", true));
    }

    #[test]
    fn profil_sans_regle_tout_revient_par_defaut() {
        let v = vue(&["jeu", "chat"]);
        let a = avec(&[pose(JEU, "jeu"), pose(DISCORD, "chat")]);
        let gestes = a.examiner(&[], false, &v, &[usage(JEU, Some("jeu")), usage("C:\\autre.exe", Some("chat"))], Motif::Appliquer);
        // « autre.exe » a été réglé dans Windows : il n'est pas touché.
        assert_eq!(gestes, [Geste::Retirer { numero: 7, pose: pose(JEU, "jeu") }]);
        // Discord était fermé : il revient par défaut dès qu'il se sert du son.
        let gestes = a.examiner(&[], false, &v, &[usage(DISCORD, Some("chat"))], Motif::Changement);
        assert_eq!(gestes, [Geste::Retirer { numero: 7, pose: pose(DISCORD, "chat") }]);
        // Changé à la main depuis : le choix fait dans Windows reste.
        let gestes = avec(&[pose(JEU, "jeu")]).examiner(&[], false, &v, &[usage(JEU, Some("chat"))], Motif::Appliquer);
        assert_eq!(gestes, [Geste::Oublier { pose: pose(JEU, "jeu") }]);
    }

    #[test]
    fn micro_et_sortie_sont_independants() {
        let r = [Regle { sortie: None, micro: Some(app("m")), ..regle(JEU, "x") }];
        let v = vue(&["jeu"]);
        let micro = Usage { sens: Sens::Micro, ..usage(JEU, None) };
        let gestes = Affectations::default().examiner(&r, false, &v, &[usage(JEU, None), micro], Motif::Changement);
        assert_eq!(gestes, [Geste::Poser { numero: 7, pose: Pose { sens: Sens::Micro, ..pose(JEU, "m") }, reprise: false }]);
    }

    #[test]
    fn le_logiciel_passe_avant_le_dossier() {
        let r = [
            dossier(r"D:\SteamLibrary", "a"),
            dossier(r"D:\SteamLibrary\steamapps\common\", "b"),
            regle(JEU, "c"),
        ];
        let id = |chemin: &str| regle_de(&r, chemin).and_then(|r| r.sortie.as_ref()).map(|a| a.id.clone());
        assert_eq!(id(&JEU.to_uppercase()).as_deref(), Some("c"));
        assert_eq!(id(r"D:\SteamLibrary\steamapps\common\Autre\jeu.exe").as_deref(), Some("b"));
        assert_eq!(id(r"D:\SteamLibrary\steam.exe").as_deref(), Some("a"));
        assert_eq!(id(r"D:\SteamLibrary2\jeu.exe"), None);
    }

    #[test]
    fn versions_dans_les_dossiers() {
        assert!(meme_logiciel(DISCORD, DISCORD_NEUF));
        assert!(meme_logiciel(JEU, &JEU.replace("D:", "E:")));
        let magasin = |v: &str| format!(r"C:\Program Files\WindowsApps\Appli.Musique_{v}_x64__abc12\Musique.exe");
        assert!(meme_logiciel(&magasin("1.5.2.0"), &magasin("1.10.0.0")));
        assert!(!meme_logiciel(JEU, &JEU.replace("Portal 2", "Portal 3")));
        assert!(!meme_logiciel(DISCORD, r"C:\Users\A\AppData\Local\DiscordPTB\app-1.0.9264\Discord.exe"));
        assert!(deja_la(&[regle(DISCORD, "x")], DISCORD_NEUF, false));
        assert!(!deja_la(&[regle(DISCORD, "x")], DISCORD, true));
        assert!(deja_la(&[dossier(r"D:\Jeux", "x")], r"d:\jeux\", true));
    }

    #[test]
    fn noms_affiches() {
        assert_eq!(nom_du_logiciel(JEU, Some("Source Engine".into())), "Portal 2");
        assert_eq!(nom_du_logiciel(DISCORD, Some(" Discord ".into())), "Discord");
        assert_eq!(nom_du_logiciel(r"C:\Jeux\Truc-Win64.exe", Some("BootstrapPackagedGame".into())), "Truc-Win64");
        assert_eq!(nom_du_logiciel(r"C:\Jeux\Truc.exe", None), "Truc");
        assert_eq!(nom_du_dossier(r"D:\SteamLibrary\steamapps\common"), "common");
        assert_eq!(nom_du_dossier("D:\\"), "D:\\");
    }
}
