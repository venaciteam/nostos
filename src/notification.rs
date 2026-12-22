//! Les messages de Nostos, envoyés comme de vraies notifications Windows : ils
//! restent dans le centre de notifications, contrairement à ceux d'une icône.
//!
//! Windows n'accepte que les applis qu'il connaît : Nostos s'inscrit avec son
//! nom et son image, dans la partie du registre propre à l'utilisateur.

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
use windows::core::{HSTRING, PCWSTR, Result};

use crate::textes::{self, Message};
use crate::{journal::noter, large, profils};

const IDENTITE: &str = "Venacity.Nostos";
const GROUPE: &str = "nostos";
const IMAGE: &[u8] = include_bytes!("../assets/logo/nostos-256.png");

fn cle() -> String {
    format!(r"Software\Classes\AppUserModelId\{IDENTITE}")
}

pub fn inscrire() {
    let image = profils::dossier().join("nostos.png");
    if std::fs::metadata(&image).map(|m| m.len()).ok() != Some(IMAGE.len() as u64) {
        let _ = std::fs::write(&image, IMAGE);
    }
    let cle = large(&cle());
    for (nom, valeur) in [("DisplayName", textes::NOM.to_string()), ("IconUri", image.display().to_string())] {
        let (nom, valeur) = (large(nom), large(&valeur));
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(cle.as_ptr()),
                PCWSTR(nom.as_ptr()),
                REG_SZ.0,
                Some(valeur.as_ptr().cast()),
                (valeur.len() * 2) as u32,
            )
        };
        if r.is_err() {
            noter(format!("inscription des notifications : {}", r.to_hresult().message()));
        }
    }
}

pub fn desinscrire() {
    let cle = large(&cle());
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(cle.as_ptr())) };
}

fn echapper(texte: &str) -> String {
    texte
        .chars()
        // Interdits dans du XML, même échappés : un nom d'appareil peut contenir n'importe quoi.
        .filter(|c| !c.is_control() || *c == '\n')
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn contenu(m: &Message) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual><audio silent=\"true\"/></toast>",
        echapper(&m.titre),
        echapper(&m.texte)
    )
}

/// Envoie un message. `perdu` est appelée, sur un autre fil, si Windows le
/// refuse après coup.
pub fn envoyer(m: &Message, perdu: impl Fn() + Send + 'static) -> Result<()> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(contenu(m)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    // Un nouveau message remplace le précédent du même sujet : l'historique ne
    // se remplit pas.
    toast.SetTag(&HSTRING::from(m.sujet))?;
    toast.SetGroup(&HSTRING::from(GROUPE))?;
    toast.Failed(&TypedEventHandler::new(move |_, _| {
        perdu();
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(IDENTITE))?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nom_d_appareil_ne_casse_pas_le_message() {
        let m = textes::appareils_absents(&["Casque <A&B> \"pro\"\u{1}".to_string()]);
        let xml = contenu(&m);
        assert!(xml.contains("Casque &lt;A&amp;B&gt; &quot;pro&quot;\nLe réglage"), "{xml}");
        let document = XmlDocument::new().unwrap();
        document.LoadXml(&HSTRING::from(xml)).unwrap();
    }
    /// À lancer hors de l'appli Claude, dont le registre est une copie privée.
    #[test]
    #[ignore = "affiche une notification"]
    fn envoi_reel() {
        inscrire();
        let m = textes::appareils_absents(&["Appareil d'essai (Nostos)".to_string()]);
        envoyer(&m, || noter("perdue")).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}
