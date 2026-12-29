//! Les profils et les réglages, gardés dans `%APPDATA%\Nostos\reglages.json`.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::regles::Sens;

/// Autre dossier de réglages, pour les essais.
const DOSSIER_ESSAI: &str = "NOSTOS_DONNEES";

/// Les quatre réglages d'un profil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Sortie,
    SortieCom,
    Micro,
    MicroCom,
}

impl Place {
    pub const TOUTES: [Place; 4] = [Place::Sortie, Place::SortieCom, Place::Micro, Place::MicroCom];

    pub fn rang(self) -> usize {
        self as usize
    }

    pub fn est_sortie(self) -> bool {
        matches!(self, Place::Sortie | Place::SortieCom)
    }

    pub fn est_communication(self) -> bool {
        matches!(self, Place::SortieCom | Place::MicroCom)
    }
}

/// Un appareil audio : l'identifiant donné par Windows, et son nom pour
/// l'afficher et le retrouver s'il change de prise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appareil {
    pub id: String,
    pub nom: String,
}

/// Un logiciel, ou tous ceux d'un dossier, et ses appareils.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Regle {
    pub nom: String,
    pub chemin: String,
    pub dossier: bool,
    /// `None` : ne pas toucher à ce réglage.
    pub sortie: Option<Appareil>,
    pub micro: Option<Appareil>,
}

impl Regle {
    pub fn appareil(&self, sens: Sens) -> Option<&Appareil> {
        match sens {
            Sens::Sortie => self.sortie.as_ref(),
            Sens::Micro => self.micro.as_ref(),
        }
    }

    pub fn regler(&mut self, sens: Sens, appareil: Option<Appareil>) {
        *match sens {
            Sens::Sortie => &mut self.sortie,
            Sens::Micro => &mut self.micro,
        } = appareil;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profil {
    pub nom: String,
    /// `None` : ne pas toucher à ce réglage.
    pub sortie: Option<Appareil>,
    pub sortie_com: Option<Appareil>,
    pub micro: Option<Appareil>,
    pub micro_com: Option<Appareil>,
    pub force: bool,
    pub logiciels: Vec<Regle>,
}

impl Profil {
    pub fn appareil(&self, place: Place) -> Option<&Appareil> {
        match place {
            Place::Sortie => self.sortie.as_ref(),
            Place::SortieCom => self.sortie_com.as_ref(),
            Place::Micro => self.micro.as_ref(),
            Place::MicroCom => self.micro_com.as_ref(),
        }
    }

    pub fn regler(&mut self, place: Place, appareil: Option<Appareil>) {
        *match place {
            Place::Sortie => &mut self.sortie,
            Place::SortieCom => &mut self.sortie_com,
            Place::Micro => &mut self.micro,
            Place::MicroCom => &mut self.micro_com,
        } = appareil;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub profils: Vec<Profil>,
    /// Rang du profil actif.
    pub actif: usize,
    /// Prévenir quand un appareil du profil manque.
    pub messages: bool,
    pub mises_a_jour: bool,
}

impl Default for Reglages {
    fn default() -> Self {
        Reglages { profils: Vec::new(), actif: 0, messages: true, mises_a_jour: true }
    }
}

/// Lecture des réglages : un fichier absent (premier lancement) n'est pas un
/// fichier illisible.
pub enum Lecture {
    Lus(Reglages),
    Absents,
    Illisibles,
}

impl Reglages {
    pub fn profil(&self) -> Option<&Profil> {
        self.profils.get(self.actif)
    }

    fn valider(mut self) -> Reglages {
        if self.actif >= self.profils.len() {
            self.actif = 0;
        }
        self
    }

    pub fn lire() -> Lecture {
        Self::lire_dans(&fichier())
    }

    pub fn lire_dans(fichier: &Path) -> Lecture {
        match std::fs::read(fichier) {
            Ok(octets) => match serde_json::from_slice::<Reglages>(&octets) {
                Ok(r) => Lecture::Lus(r.valider()),
                Err(_) => Lecture::Illisibles,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Lecture::Absents,
            Err(_) => Lecture::Illisibles,
        }
    }

    pub fn enregistrer(&self) -> std::io::Result<()> {
        self.enregistrer_dans(&fichier())
    }

    pub fn enregistrer_dans(&self, fichier: &Path) -> std::io::Result<()> {
        ecrire(fichier, &serde_json::to_vec_pretty(self)?)
    }
}

/// Écrit à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
pub fn ecrire(fichier: &Path, octets: &[u8]) -> std::io::Result<()> {
    if let Some(d) = fichier.parent() {
        std::fs::create_dir_all(d)?;
    }
    let provisoire = fichier.with_extension("json.tmp");
    let mut f = std::fs::File::create(&provisoire)?;
    f.write_all(octets)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&provisoire, fichier)
}

pub fn dossier() -> PathBuf {
    if let Some(d) = std::env::var_os(DOSSIER_ESSAI).filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Nostos")
}

fn fichier() -> PathBuf {
    dossier().join("reglages.json")
}

/// Met de côté un fichier illisible, plutôt que de l'écraser.
pub fn mettre_de_cote() {
    let f = fichier();
    let _ = std::fs::rename(&f, f.with_extension("illisible.json"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporaire(nom: &str) -> PathBuf {
        std::env::temp_dir().join(format!("nostos-essai-{}-{nom}", std::process::id())).join("reglages.json")
    }

    #[test]
    fn aller_retour() {
        let f = temporaire("aller-retour");
        let r = Reglages {
            profils: vec![Profil {
                nom: "Bureau".into(),
                sortie: Some(Appareil { id: "{0.0.0}.{a}".into(), nom: "Écran (NVIDIA)".into() }),
                force: true,
                logiciels: vec![Regle {
                    nom: "Jeux".into(),
                    chemin: r"D:\Jeux".into(),
                    dossier: true,
                    sortie: Some(Appareil { id: "{0.0.0}.{b}".into(), nom: "Game".into() }),
                    micro: None,
                }],
                ..Default::default()
            }],
            messages: false,
            ..Default::default()
        };
        assert!(matches!(Reglages::lire_dans(&f), Lecture::Absents));
        r.enregistrer_dans(&f).unwrap();
        r.enregistrer_dans(&f).unwrap();
        let Lecture::Lus(lu) = Reglages::lire_dans(&f) else { panic!("illisible") };
        assert_eq!(lu, r);
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }

    #[test]
    fn fichier_abime_ou_incomplet() {
        let f = temporaire("abime");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "{ \"profils\": [").unwrap();
        assert!(matches!(Reglages::lire_dans(&f), Lecture::Illisibles));
        // Un réglage inconnu (version plus récente) ou manquant ne gêne pas ; un rang hors liste non plus.
        std::fs::write(&f, r#"{"profils":[{"nom":"A","couleur":3}],"actif":7}"#).unwrap();
        let Lecture::Lus(lu) = Reglages::lire_dans(&f) else { panic!("illisible") };
        assert_eq!((lu.actif, lu.messages, lu.mises_a_jour), (0, true, true));
        // Profil d'une version sans règles par logiciel.
        assert!(lu.profils[0].logiciels.is_empty());
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }
}
