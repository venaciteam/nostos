//! Tous les textes affichés par l'icône et ses messages. Ceux de la fenêtre de
//! réglages sont dans `ui/reglages.slint`.

use crate::profils::Place;

pub const NOM: &str = "Nostos";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn place(place: Place) -> &'static str {
    match place {
        Place::Sortie => "Sortie audio",
        Place::SortieCom => "Sortie de communication",
        Place::Micro => "Micro",
        Place::MicroCom => "Micro de communication",
    }
}

pub const NE_PAS_TOUCHER: &str = "Ne pas toucher";
pub const PREMIER_PROFIL: &str = "Mon profil";

pub fn nouveau_profil(existants: &[String]) -> String {
    (1..).map(|n| if n == 1 { "Nouveau profil".to_string() } else { format!("Nouveau profil {n}") })
        .find(|nom| !existants.contains(nom))
        .unwrap_or_default()
}

pub fn absent(nom: &str) -> String {
    format!("{nom} (non détecté)")
}

// Menu de l'icône.
pub const MENU_AUCUN_PROFIL: &str = "Créer un profil…";
pub const MENU_REMETTRE: &str = "Remettre le profil en place";
pub const MENU_FORCE: &str = "Mode forcé";
pub const MENU_REGLAGES: &str = "Réglages…";
pub const MENU_DEMARRAGE: &str = "Lancer avec Windows";
pub const MENU_CHERCHER: &str = "Rechercher une mise à jour";
pub const MENU_CHERCHE: &str = "Recherche d'une mise à jour…";
pub const MENU_QUITTER: &str = "Quitter";

pub fn menu_installer(version: &str) -> String {
    format!("Installer la version {version}")
}

pub fn menu_absent(nom: &str) -> String {
    format!("      Non détecté : {nom}")
}

pub fn version() -> String {
    format!("{NOM} {VERSION}")
}

// Info-bulle (127 caractères au plus).
pub fn bulle(profil: Option<&str>, force: bool, absents: usize, tenue: bool) -> String {
    let mut lignes = vec![match profil {
        None => format!("{NOM} : aucun profil"),
        Some(p) => format!("{NOM} : {}", raccourcir(p, 40)),
    }];
    if force {
        lignes.push(MENU_FORCE.into());
    }
    match absents {
        0 => {}
        1 => lignes.push("En attente d'un appareil".into()),
        n => lignes.push(format!("En attente de {n} appareils")),
    }
    if tenue {
        lignes.push("Son laissé à un autre logiciel".into());
    }
    lignes.join("\n")
}

pub fn raccourcir(texte: &str, max: usize) -> String {
    if texte.chars().count() <= max {
        return texte.to_string();
    }
    let mut t: String = texte.chars().take(max - 1).collect();
    t.push('…');
    t
}

// Messages.
pub struct Message {
    /// Un message remplace le précédent du même sujet.
    pub sujet: &'static str,
    pub titre: String,
    pub texte: String,
}

fn message(sujet: &'static str, titre: &str, texte: impl Into<String>) -> Message {
    Message { sujet, titre: titre.into(), texte: texte.into() }
}

pub fn appareils_absents(noms: &[String]) -> Message {
    let liste = noms.iter().map(|n| raccourcir(n, 60)).collect::<Vec<_>>().join("\n");
    if noms.len() == 1 {
        message("absent", "Appareil audio non détecté", format!("{liste}\nLe réglage sera remis à son retour."))
    } else {
        message("absent", "Appareils audio non détectés", format!("{liste}\nLes réglages seront remis à leur retour."))
    }
}

pub fn changement_annule(place_changee: Place, profil: &str) -> Message {
    message(
        "annule",
        "Changement annulé par le mode forcé",
        format!(
            "{} : l'appareil du profil « {} » a été remis. Pour en changer, choisir un autre profil ou couper le mode forcé.",
            place(place_changee),
            raccourcir(profil, 40)
        ),
    )
}

pub fn regle_remise(logiciel: &str, profil: &str) -> Message {
    message(
        "annule",
        "Changement annulé par le mode forcé",
        format!(
            "{} : l'appareil du profil « {} » a été remis. Pour en changer, modifier le profil ou couper le mode forcé.",
            raccourcir(logiciel, 60),
            raccourcir(profil, 40)
        ),
    )
}

pub fn bras_de_fer() -> Message {
    message(
        "pause",
        "Nostos se met en pause 2 minutes",
        "Un autre logiciel change sans cesse les appareils audio. Vérifier qu'un seul outil s'en occupe.",
    )
}

pub fn refus_de_windows() -> Message {
    message(
        "refus",
        "Windows a refusé le réglage audio",
        "Une mise à jour de Windows a pu changer son fonctionnement. Nostos cherche une version réparée.",
    )
}

pub fn audio_indisponible() -> Message {
    message("audio", "Audio de Windows indisponible", "Nostos n'arrive pas à lire les appareils audio. Nouvel essai dans quelques minutes.")
}

pub fn mis_a_jour() -> Message {
    message("maj", "Nostos a été mis à jour", format!("Version {VERSION} installée."))
}

pub fn a_jour() -> Message {
    message("maj", "Nostos est à jour", format!("Version {VERSION}."))
}

pub fn maj_disponible(version: &str) -> Message {
    message("maj", "Mise à jour disponible", format!("La version {version} peut être installée depuis le menu de l'icône."))
}

pub fn maj_impossible() -> Message {
    message("maj", "Mise à jour impossible", "Vérifier la connexion à Internet, puis réessayer depuis le menu de l'icône.")
}

pub fn reglages_illisibles() -> Message {
    message(
        "reglages",
        "Réglages illisibles",
        "Le fichier de réglages était abîmé. Il a été mis de côté et les profils sont à refaire.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_textes_tiennent_dans_les_limites_de_windows() {
        let long = "Très long nom d'appareil audio ".repeat(8);
        let taille = |t: &str| t.encode_utf16().count();
        assert!(taille(&bulle(Some(&long), true, 4, true)) <= 127);
        for m in [
            appareils_absents(&[long.clone(), long.clone(), long.clone()]),
            changement_annule(Place::MicroCom, &long),
            regle_remise(&long, &long),
            bras_de_fer(),
            refus_de_windows(),
            audio_indisponible(),
            reglages_illisibles(),
            maj_impossible(),
        ] {
            assert!(taille(&m.titre) <= 63, "{}", m.titre);
            assert!(taille(&m.texte) <= 255, "{}", m.texte);
        }
    }

    #[test]
    fn nom_libre_pour_un_nouveau_profil() {
        assert_eq!(nouveau_profil(&[]), "Nouveau profil");
        assert_eq!(nouveau_profil(&["Nouveau profil".into(), "Nouveau profil 2".into()]), "Nouveau profil 3");
    }
}
