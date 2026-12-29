//! Le dialogue avec Windows : lister les appareils audio, lire et changer ceux
//! par défaut, être prévenu quand quelque chose change.
//!
//! La lecture passe par des fonctions documentées. Le changement passe par
//! `IPolicyConfig`, que Microsoft ne documente pas (c'est ce qu'emploie le
//! panneau Son) : chaque changement est donc relu, pour savoir si Windows l'a
//! vraiment pris.

use std::ffi::c_void;

use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName};
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result, implement, interface};

use crate::diffusion::Programme;
use crate::moteur::Vue;
use crate::profils::{Appareil, Place};

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Seule la position de `SetDefaultEndpoint` compte : les méthodes qui la
/// précèdent ne sont jamais appelées.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn GetMixFormat(&self, id: PCWSTR, format: *mut c_void) -> HRESULT;
    unsafe fn GetDeviceFormat(&self, id: PCWSTR, defaut: i32, format: *mut c_void) -> HRESULT;
    unsafe fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    unsafe fn SetDeviceFormat(&self, id: PCWSTR, format: *mut c_void, mixage: *mut c_void) -> HRESULT;
    unsafe fn GetProcessingPeriod(&self, id: PCWSTR, defaut: i32, periode: *mut c_void, minimum: *mut c_void) -> HRESULT;
    unsafe fn SetProcessingPeriod(&self, id: PCWSTR, periode: *mut c_void) -> HRESULT;
    unsafe fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    unsafe fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    unsafe fn GetPropertyValue(&self, id: PCWSTR, cle: *const c_void, valeur: *mut c_void) -> HRESULT;
    unsafe fn SetPropertyValue(&self, id: PCWSTR, cle: *const c_void, valeur: *mut c_void) -> HRESULT;
    unsafe fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// Nouvelles envoyées par Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nouvelle {
    /// Un appareil est arrivé, parti, activé ou désactivé.
    Appareils,
    /// L'appareil par défaut a changé.
    Defaut,
}

pub struct Audio {
    enumerateur: IMMDeviceEnumerator,
    ecoute: Option<IMMNotificationClient>,
}

impl Audio {
    /// COM doit être ouvert sur ce fil.
    pub fn ouvrir() -> Result<Audio> {
        let enumerateur = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Audio { enumerateur, ecoute: None })
    }

    /// `prevenir` est appelée sur un fil de Windows, qui tient alors un verrou
    /// du système audio : elle doit rendre la main aussitôt, sans rien demander
    /// à l'audio.
    pub fn ecouter(&mut self, prevenir: impl Fn(Nouvelle) + Send + Sync + 'static) -> Result<()> {
        let client: IMMNotificationClient = Ecoute { prevenir: Box::new(prevenir) }.into();
        unsafe { self.enumerateur.RegisterEndpointNotificationCallback(&client)? };
        self.ecoute = Some(client);
        Ok(())
    }

    pub fn enumerateur(&self) -> &IMMDeviceEnumerator {
        &self.enumerateur
    }

    pub fn vue(&self) -> Result<Vue> {
        let mut vue = Vue { sorties: self.lister(eRender)?, entrees: self.lister(eCapture)?, ..Default::default() };
        for place in Place::TOUTES {
            // La sortie (ou le micro) « classique » compte deux rôles, que
            // Windows règle ensemble : s'ils diffèrent, la place n'est pas en ordre.
            let ids: Vec<_> = roles(place).iter().map(|r| self.defaut(flux(place), *r)).collect();
            let tous_egaux = ids.windows(2).all(|p| p[0] == p[1]);
            vue.defauts[place.rang()] = if tous_egaux { ids[0].clone() } else { None };
        }
        Ok(vue)
    }

    fn lister(&self, flux: EDataFlow) -> Result<Vec<Appareil>> {
        unsafe {
            let liste = self.enumerateur.EnumAudioEndpoints(flux, DEVICE_STATE_ACTIVE)?;
            let mut appareils = Vec::new();
            for i in 0..liste.GetCount()? {
                // Un appareil peut partir pendant la lecture : il est alors sauté.
                let Ok(appareil) = liste.Item(i) else { continue };
                let Ok(id) = identifiant(&appareil) else { continue };
                appareils.push(Appareil { nom: nom(&appareil).unwrap_or_else(|_| id.clone()), id });
            }
            Ok(appareils)
        }
    }

    fn defaut(&self, flux: EDataFlow, role: ERole) -> Option<String> {
        unsafe { self.enumerateur.GetDefaultAudioEndpoint(flux, role).and_then(|a| identifiant(&a)).ok() }
    }

    /// Programmes qui se servent en ce moment de cet appareil, pour jouer un son
    /// ou pour l'écouter : un logiciel de diffusion à distance écoute la sortie
    /// qu'il envoie. Les sons de Windows ne comptent pas.
    pub fn utilisateurs(&self, id: &str) -> Result<Vec<Programme>> {
        let large = crate::large(id);
        unsafe {
            let appareil = self.enumerateur.GetDevice(PCWSTR(large.as_ptr()))?;
            let gestion: IAudioSessionManager2 = appareil.Activate(CLSCTX_ALL, None)?;
            let sessions = gestion.GetSessionEnumerator()?;
            let mut programmes: Vec<Programme> = Vec::new();
            for i in 0..sessions.GetCount()? {
                // Une session peut se fermer pendant la lecture : elle est alors sautée.
                let Ok(session) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if session.GetState() != Ok(AudioSessionStateActive) || session.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                let Ok(numero) = session.GetProcessId() else { continue };
                if numero != 0 && programmes.iter().all(|p| p.numero != numero) {
                    let nom = session.GetSessionIdentifier().map(|t| nom_du_programme(&reprendre(t))).unwrap_or_default();
                    programmes.push(Programme { numero, nom });
                }
            }
            Ok(programmes)
        }
    }

    /// Appareil relié au PC, et non créé par un logiciel. Faux si Windows ne le dit pas.
    pub fn materiel(&self, id: &str) -> bool {
        let origine = self.origine(id);
        ["USB", "HDAUDIO", "BTH"].iter().any(|o| origine.starts_with(o))
    }

    /// Appareil créé par un logiciel, sans matériel derrière.
    pub fn virtuel(&self, id: &str) -> bool {
        ["ROOT", "SWD"].contains(&self.origine(id).as_str())
    }

    /// Ce qui a amené l'appareil dans Windows : USB, ROOT… Vide si Windows ne le dit pas.
    fn origine(&self, id: &str) -> String {
        let large = crate::large(id);
        let origine = unsafe {
            self.enumerateur
                .GetDevice(PCWSTR(large.as_ptr()))
                .and_then(|a| propriete(&a, &PKEY_Device_EnumeratorName))
        };
        origine.unwrap_or_default().to_uppercase()
    }

    /// Change l'appareil par défaut, puis vérifie que Windows l'a pris.
    pub fn regler(&self, place: Place, id: &str) -> std::result::Result<(), Refus> {
        let large = crate::large(id);
        let reglage: IPolicyConfig = unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }
            .map_err(|e| Refus::Interface(e.code().0))?;
        for role in roles(place) {
            let r = unsafe { reglage.SetDefaultEndpoint(PCWSTR(large.as_ptr()), *role) };
            if r.is_err() {
                return Err(Refus::Appel(r.0));
            }
        }
        if roles(place).iter().all(|r| self.defaut(flux(place), *r).as_deref() == Some(id)) {
            Ok(())
        } else {
            Err(Refus::SansEffet)
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        if let Some(client) = self.ecoute.take() {
            let _ = unsafe { self.enumerateur.UnregisterEndpointNotificationCallback(&client) };
        }
    }
}

/// Pourquoi Windows n'a pas pris le changement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refus {
    /// L'interface non documentée a disparu ou changé.
    Interface(i32),
    Appel(i32),
    /// Windows répond « c'est fait », mais l'appareil n'a pas changé.
    SansEffet,
}

impl std::fmt::Display for Refus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refus::Interface(c) => write!(f, "interface de réglage indisponible (0x{c:08X})"),
            Refus::Appel(c) => write!(f, "refus de Windows (0x{c:08X})"),
            Refus::SansEffet => write!(f, "accepté par Windows, mais sans effet"),
        }
    }
}

fn flux(place: Place) -> EDataFlow {
    if place.est_sortie() { eRender } else { eCapture }
}

fn roles(place: Place) -> &'static [ERole] {
    if place.est_communication() { &[eCommunications] } else { &[eConsole, eMultimedia] }
}

/// Texte alloué par Windows : copié puis libéré.
pub unsafe fn reprendre(texte: PWSTR) -> String {
    unsafe {
        let copie = texte.to_string().unwrap_or_default();
        CoTaskMemFree(Some(texte.0 as *const c_void));
        copie
    }
}

fn identifiant(appareil: &IMMDevice) -> Result<String> {
    unsafe { Ok(reprendre(appareil.GetId()?)) }
}

fn nom(appareil: &IMMDevice) -> Result<String> {
    propriete(appareil, &PKEY_Device_FriendlyName)
}

fn propriete(appareil: &IMMDevice, cle: &PROPERTYKEY) -> Result<String> {
    unsafe {
        let proprietes = appareil.OpenPropertyStore(STGM_READ)?;
        let valeur = proprietes.GetValue(cle)?;
        Ok(reprendre(PropVariantToStringAlloc(&valeur)?))
    }
}

/// Tous les programmes ouverts, y compris ceux qui ont plus de droits que Nostos.
pub fn programmes_ouverts() -> Vec<Programme> {
    let mut programmes = Vec::new();
    unsafe {
        let Ok(liste) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return programmes };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut lu = Process32FirstW(liste, &mut p);
        while lu.is_ok() {
            let fin = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            let nom = String::from_utf16_lossy(&p.szExeFile[..fin]).to_lowercase();
            programmes.push(Programme { numero: p.th32ProcessID, nom });
            lu = Process32NextW(liste, &mut p);
        }
        let _ = CloseHandle(liste);
    }
    programmes
}

/// Le nom est lu dans l'identifiant de la session audio
/// (« {appareil}|\Device\…\sunshine.exe%b{…} ») : le demander au programme échoue
/// quand il a plus de droits que Nostos, ce qui est le cas des services de
/// diffusion à distance.
fn nom_du_programme(session: &str) -> String {
    let chemin = session.split_once('|').map_or("", |(_, suite)| suite);
    let chemin = chemin.rsplit_once("%b").map_or(chemin, |(avant, _)| avant);
    let nom = chemin.rsplit('\\').next().unwrap_or_default();
    if nom.starts_with('#') { String::new() } else { nom.to_lowercase() }
}

#[implement(IMMNotificationClient)]
struct Ecoute {
    prevenir: Box<dyn Fn(Nouvelle) + Send + Sync>,
}

impl IMMNotificationClient_Impl for Ecoute_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.prevenir)(Nouvelle::Appareils);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        (self.prevenir)(Nouvelle::Appareils);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        (self.prevenir)(Nouvelle::Appareils);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        (self.prevenir)(Nouvelle::Defaut);
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    #[test]
    fn nom_du_programme_dans_l_identifiant_de_session() {
        let id = r"{0.0.0.00000000}.{a72b1a41}|\Device\HarddiskVolume4\Program Files\Apollo\Sunshine.exe%b{00000000-0000}";
        assert_eq!(nom_du_programme(id), "sunshine.exe");
        assert_eq!(nom_du_programme("{0.0.0.00000000}.{a72b1a41}|#%b{A9EF3FD9-4240}"), "");
        assert_eq!(nom_du_programme(""), "");
    }

    /// Règle chaque place sur l'appareil qui y est déjà : rien ne change, mais
    /// l'interface non documentée est vraiment appelée.
    #[test]
    #[ignore = "parle à l'audio du PC"]
    fn windows_accepte_le_reglage() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let audio = Audio::ouvrir().unwrap();
        let avant = audio.vue().unwrap();
        for place in Place::TOUTES {
            let Some(id) = &avant.defauts[place.rang()] else { continue };
            assert_eq!(audio.regler(place, id), Ok(()), "{place:?}");
        }
        assert_eq!(audio.vue().unwrap().defauts, avant.defauts);
    }
}
