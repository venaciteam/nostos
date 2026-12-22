//! Mise à jour automatique, par Velopack.
//!
//! Elle tourne sur son propre fil et ne dépend pas de la partie audio : si une
//! mise à jour de Windows casse le réglage des appareils, la version réparée
//! peut quand même arriver.
//!
//! Sans effet quand Nostos n'a pas été installé par `Nostos-Setup.exe`.

use velopack::sources::{GithubSource, UpdateSource};
use velopack::{UpdateCheck, UpdateInfo, UpdateManager};

const DEPOT: &str = "https://github.com/venaciteam/nostos";
/// Argument de relance après une installation.
pub const ARGUMENT: &str = "--apres-maj";
/// Au-delà, une version qui ne s'installe pas n'est plus tentée toute seule.
const ESSAIS_MAX: u32 = 2;

pub enum Resultat {
    AJour,
    /// Trouvée, pas téléchargée (mises à jour automatiques coupées).
    Disponible(Box<UpdateInfo>),
    /// Téléchargée, prête à être installée.
    Prete(Box<UpdateInfo>),
    Echec(String),
}

pub fn version(info: &UpdateInfo) -> String {
    info.TargetFullRelease.Version.clone()
}

fn source() -> Box<dyn UpdateSource> {
    // Pour les essais seulement : dossier de paquets à la place du dépôt.
    #[cfg(feature = "essai-maj")]
    if let Some(s) = std::env::var("NOSTOS_MAJ_SOURCE").ok().filter(|s| !s.trim().is_empty()) {
        return Box::new(velopack::sources::AutoSource::new(s.trim()));
    }
    Box::new(GithubSource::new(DEPOT, None, false))
}

fn gestionnaire() -> Result<UpdateManager, velopack::Error> {
    UpdateManager::new_boxed(source(), None, None)
}

/// Cherche une version plus récente, sur un autre fil. `telecharger` dit s'il
/// faut aussi la rapatrier.
pub fn chercher(telecharger: bool, rendre: impl FnOnce(Resultat) + Send + 'static) {
    std::thread::spawn(move || {
        let resultat = gestionnaire().and_then(|g| match g.check_for_updates()? {
            UpdateCheck::UpdateAvailable(info) if telecharger => {
                g.download_updates(&info, None)?;
                Ok(Resultat::Prete(info))
            }
            UpdateCheck::UpdateAvailable(info) => Ok(Resultat::Disponible(info)),
            _ => Ok(Resultat::AJour),
        });
        rendre(resultat.unwrap_or_else(|e| Resultat::Echec(e.to_string())));
    });
}

/// Confie l'installation à Velopack, qui attend la fermeture de Nostos puis le
/// relance. Nostos doit quitter aussitôt après.
pub fn installer(info: &UpdateInfo, a_blanc: bool) -> Result<(), String> {
    let mut arguments = vec![ARGUMENT];
    if a_blanc {
        arguments.push(crate::A_BLANC);
    }
    gestionnaire()
        .and_then(|g| g.wait_exit_then_apply_updates(&info.TargetFullRelease, true, true, arguments))
        .map_err(|e| e.to_string())
}

fn fichier_essais() -> std::path::PathBuf {
    crate::profils::dossier().join("mise-a-jour.json")
}

/// Compte les installations tentées pour une version. Faux quand elle a déjà
/// échoué assez de fois : sans cela, une installation impossible relancerait
/// Nostos en boucle.
pub fn essai_permis(version: &str) -> bool {
    let fichier = fichier_essais();
    let (connue, n) = std::fs::read(&fichier)
        .ok()
        .and_then(|o| serde_json::from_slice::<(String, u32)>(&o).ok())
        .unwrap_or_default();
    let n = if connue == version { n + 1 } else { 1 };
    if n > ESSAIS_MAX {
        return false;
    }
    let _ = std::fs::create_dir_all(crate::profils::dossier());
    std::fs::write(&fichier, serde_json::to_vec(&(version, n)).unwrap_or_default()).is_ok()
}
