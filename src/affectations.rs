//! Le dialogue avec Windows pour les règles par logiciel : quels programmes se
//! servent du son, quel appareil Windows leur garde, et comment le changer.
//!
//! Le réglage passe par la même fonction que le mélangeur de volume, que
//! Microsoft ne documente pas. Elle ne vaut que pour un programme ouvert qui se
//! sert du son ; Windows retient ensuite le réglage. Sa voisine, qui efface les
//! réglages de tous les logiciels d'un coup, n'est jamais appelée.

use std::ffi::c_void;
use std::mem::{transmute, transmute_copy};

use windows::Win32::Foundation::{CloseHandle, E_INVALIDARG, ERROR_SUCCESS};
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2, IAudioSessionNotification,
    IAudioSessionNotification_Impl, IMMDeviceEnumerator, eCommunications, eConsole, eMultimedia,
};
use windows::Win32::Storage::FileSystem::{GetLogicalDrives, QueryDosDeviceW};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SAM_FLAGS, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Ref, Result, implement, interface, w};

use crate::audio::{Refus, reprendre};
use crate::large;
use crate::moteur::Vue;
use crate::regles::{Pose, Sens, Usage};

/// Seule la position des deux dernières méthodes compte : les autres ne sont
/// jamais appelées. Windows 11.
#[interface("ab3d4648-e242-459f-b02f-541c70306324")]
unsafe trait IPolitique11: IUnknown {
    unsafe fn r00(&self) -> HRESULT;
    unsafe fn r01(&self) -> HRESULT;
    unsafe fn r02(&self) -> HRESULT;
    unsafe fn r03(&self) -> HRESULT;
    unsafe fn r04(&self) -> HRESULT;
    unsafe fn r05(&self) -> HRESULT;
    unsafe fn r06(&self) -> HRESULT;
    unsafe fn r07(&self) -> HRESULT;
    unsafe fn r08(&self) -> HRESULT;
    unsafe fn r09(&self) -> HRESULT;
    unsafe fn r10(&self) -> HRESULT;
    unsafe fn r11(&self) -> HRESULT;
    unsafe fn r12(&self) -> HRESULT;
    unsafe fn r13(&self) -> HRESULT;
    unsafe fn r14(&self) -> HRESULT;
    unsafe fn r15(&self) -> HRESULT;
    unsafe fn r16(&self) -> HRESULT;
    unsafe fn r17(&self) -> HRESULT;
    unsafe fn r18(&self) -> HRESULT;
    unsafe fn r19(&self) -> HRESULT;
    unsafe fn r20(&self) -> HRESULT;
    unsafe fn r21(&self) -> HRESULT;
    unsafe fn Regler(&self, numero: u32, flux: i32, role: i32, appareil: *mut c_void) -> HRESULT;
    unsafe fn Lire(&self, numero: u32, flux: i32, role: i32, appareil: *mut *mut c_void) -> HRESULT;
}

/// La même, dans l'ordre de Windows 10.
#[interface("2a59116d-6c4f-45e0-a74f-707e3fef9258")]
unsafe trait IPolitique10: IUnknown {
    unsafe fn r00(&self) -> HRESULT;
    unsafe fn r01(&self) -> HRESULT;
    unsafe fn r02(&self) -> HRESULT;
    unsafe fn r03(&self) -> HRESULT;
    unsafe fn r04(&self) -> HRESULT;
    unsafe fn r05(&self) -> HRESULT;
    unsafe fn r06(&self) -> HRESULT;
    unsafe fn r07(&self) -> HRESULT;
    unsafe fn r08(&self) -> HRESULT;
    unsafe fn r09(&self) -> HRESULT;
    unsafe fn r10(&self) -> HRESULT;
    unsafe fn r11(&self) -> HRESULT;
    unsafe fn r12(&self) -> HRESULT;
    unsafe fn r13(&self) -> HRESULT;
    unsafe fn r14(&self) -> HRESULT;
    unsafe fn r15(&self) -> HRESULT;
    unsafe fn Regler(&self, numero: u32, flux: i32, role: i32, appareil: *mut c_void) -> HRESULT;
    unsafe fn Lire(&self, numero: u32, flux: i32, role: i32, appareil: *mut *mut c_void) -> HRESULT;
}

enum Politique {
    Onze(IPolitique11),
    Dix(IPolitique10),
}

const PREFIXE: &str = r"\\?\SWD#MMDEVAPI#";
const SUFFIXE_SORTIE: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";
const SUFFIXE_MICRO: &str = "#{2eef81be-33fa-4800-9670-1cd474972c3f}";

fn flux(sens: Sens) -> i32 {
    match sens {
        Sens::Sortie => 0,
        Sens::Micro => 1,
    }
}

fn suffixe(sens: Sens) -> &'static str {
    match sens {
        Sens::Sortie => SUFFIXE_SORTIE,
        Sens::Micro => SUFFIXE_MICRO,
    }
}

impl Politique {
    fn ouvrir() -> std::result::Result<Politique, Refus> {
        let nom = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            if let Ok(p) = RoGetActivationFactory::<IPolitique11>(&nom) {
                return Ok(Politique::Onze(p));
            }
            RoGetActivationFactory::<IPolitique10>(&nom).map(Politique::Dix).map_err(|e| Refus::Interface(e.code().0))
        }
    }

    fn lire(&self, numero: u32, sens: Sens) -> Option<String> {
        let mut texte: *mut c_void = std::ptr::null_mut();
        let r = unsafe {
            match self {
                Politique::Onze(p) => p.Lire(numero, flux(sens), eMultimedia.0, &mut texte),
                Politique::Dix(p) => p.Lire(numero, flux(sens), eMultimedia.0, &mut texte),
            }
        };
        // Le texte appartient désormais à Nostos, qui le libère en sortant d'ici.
        let texte: HSTRING = unsafe { transmute(texte) };
        r.is_ok().then(|| identifiant(&texte.to_string(), sens)).flatten()
    }

    /// `None` : retour à l'appareil par défaut.
    fn regler(&self, numero: u32, sens: Sens, id: Option<&str>) -> std::result::Result<(), Refus> {
        let appareil = id.map(|id| HSTRING::from(format!("{PREFIXE}{id}{}", suffixe(sens)))).unwrap_or_default();
        for role in [eMultimedia, eConsole, eCommunications] {
            let r = unsafe {
                let texte: *mut c_void = transmute_copy(&appareil);
                match self {
                    Politique::Onze(p) => p.Regler(numero, flux(sens), role.0, texte),
                    Politique::Dix(p) => p.Regler(numero, flux(sens), role.0, texte),
                }
            };
            // Le mélangeur de Windows ne règle pas les communications : un refus là n'est pas un échec.
            if r.is_err() && role != eCommunications {
                return Err(Refus::Appel(r.0));
            }
        }
        match id {
            Some(id) if self.lire(numero, sens).as_deref() != Some(id) => Err(Refus::SansEffet),
            _ => Ok(()),
        }
    }
}

/// Identifiant d'appareil dans le texte que garde Windows.
fn identifiant(texte: &str, sens: Sens) -> Option<String> {
    texte.strip_prefix(PREFIXE)?.strip_suffix(suffixe(sens)).map(str::to_string)
}

/// Programme fermé entre la lecture et le réglage, ou qui ne se sert pas encore du son.
pub fn pas_pret(refus: Refus) -> bool {
    refus == Refus::Appel(E_INVALIDARG.0)
}

pub fn poser(numero: u32, pose: &Pose) -> std::result::Result<(), Refus> {
    Politique::ouvrir()?.regler(numero, pose.sens, Some(&pose.id))
}

pub fn retirer(numero: u32, sens: Sens) -> std::result::Result<(), Refus> {
    Politique::ouvrir()?.regler(numero, sens, None)
}

/// Écoute l'arrivée de nouveaux sons sur un appareil.
struct Oreille {
    id: String,
    gestion: IAudioSessionManager2,
    client: IAudioSessionNotification,
}

impl Drop for Oreille {
    fn drop(&mut self) {
        let _ = unsafe { self.gestion.UnregisterSessionNotification(&self.client) };
    }
}

/// Prévient quand un programme commence à se servir du son, sans rien surveiller en boucle.
#[derive(Default)]
pub struct Oreilles {
    ouvertes: Vec<Oreille>,
}

impl Oreilles {
    /// Suit les appareils présents. `prevenir` est appelée sur un fil de Windows :
    /// elle rend la main aussitôt.
    pub fn suivre<F: Fn() + Send + Sync + Clone + 'static>(&mut self, enumerateur: &IMMDeviceEnumerator, vue: &Vue, prevenir: F) {
        let presents = || vue.sorties.iter().chain(&vue.entrees);
        self.ouvertes.retain(|o| presents().any(|a| a.id == o.id));
        for a in presents() {
            if self.ouvertes.iter().any(|o| o.id == a.id) {
                continue;
            }
            let id = large(&a.id);
            let ouverte: Result<Oreille> = (|| unsafe {
                let gestion: IAudioSessionManager2 = enumerateur.GetDevice(PCWSTR(id.as_ptr()))?.Activate(CLSCTX_ALL, None)?;
                let client: IAudioSessionNotification = NouveauSon { prevenir: Box::new(prevenir.clone()) }.into();
                gestion.RegisterSessionNotification(&client)?;
                // Sans cette lecture, Windows ne prévient de rien.
                let _ = gestion.GetSessionEnumerator()?.GetCount()?;
                Ok(Oreille { id: a.id.clone(), gestion, client })
            })();
            if let Ok(o) = ouverte {
                self.ouvertes.push(o);
            }
        }
    }

    pub fn fermer(&mut self) {
        self.ouvertes.clear();
    }
}

#[implement(IAudioSessionNotification)]
struct NouveauSon {
    prevenir: Box<dyn Fn() + Send + Sync>,
}

impl IAudioSessionNotification_Impl for NouveauSon_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        (self.prevenir)();
        Ok(())
    }
}

/// Programmes qui ont un son ouvert, même silencieux, et l'appareil que Windows
/// leur garde.
pub fn usages(enumerateur: &IMMDeviceEnumerator, vue: &Vue) -> Vec<Usage> {
    let politique = Politique::ouvrir().ok();
    let disques = disques();
    let mut usages: Vec<Usage> = Vec::new();
    for sens in Sens::TOUS {
        let appareils = if sens == Sens::Sortie { &vue.sorties } else { &vue.entrees };
        for a in appareils {
            let _ = sessions(enumerateur, &a.id, |numero, session| {
                if usages.iter().any(|u| u.numero == numero && u.sens == sens) {
                    return;
                }
                // Windows donne déjà le chemin : le programme (un jeu protégé, par exemple) n'est
                // interrogé que sinon.
                let Some(chemin) = chemin_de_session(session, &disques).or_else(|| chemin_du_programme(numero)) else { return };
                let actuel = politique.as_ref().and_then(|p| p.lire(numero, sens));
                usages.push(Usage { numero, chemin, sens, actuel });
            });
        }
    }
    usages
}

fn sessions(enumerateur: &IMMDeviceEnumerator, id: &str, mut f: impl FnMut(u32, &str)) -> Result<()> {
    let id = large(id);
    unsafe {
        let gestion: IAudioSessionManager2 = enumerateur.GetDevice(PCWSTR(id.as_ptr()))?.Activate(CLSCTX_ALL, None)?;
        let liste = gestion.GetSessionEnumerator()?;
        for i in 0..liste.GetCount()? {
            let Ok(session) = liste.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState() == Ok(AudioSessionStateExpired) {
                continue;
            }
            // Le numéro 0 porte les sons de Windows.
            let Ok(numero) = session.GetProcessId() else { continue };
            if numero != 0 {
                f(numero, &session.GetSessionIdentifier().map(|t| reprendre(t)).unwrap_or_default());
            }
        }
    }
    Ok(())
}

/// Lettres des disques et leur nom pour Windows (« \Device\HarddiskVolume4 »).
fn disques() -> Vec<(String, String)> {
    let presents = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| presents & (1 << i) != 0)
        .filter_map(|i| {
            let lettre = format!("{}:", (b'A' + i) as char);
            let nom = large(&lettre);
            let mut tampon = [0u16; 512];
            let n = unsafe { QueryDosDeviceW(PCWSTR(nom.as_ptr()), Some(&mut tampon)) };
            let fin = tampon.iter().position(|c| *c == 0).unwrap_or(0);
            (n != 0 && fin != 0).then(|| (lettre, String::from_utf16_lossy(&tampon[..fin])))
        })
        .collect()
}

/// « \Device\HarddiskVolume4\Jeux\a.exe » → « D:\Jeux\a.exe ».
fn avec_lettre(chemin: &str, disques: &[(String, String)]) -> Option<String> {
    disques.iter().find_map(|(lettre, nom)| {
        let suite = chemin.strip_prefix(nom.as_str())?;
        suite.starts_with('\\').then(|| format!("{lettre}{suite}"))
    })
}

/// Le chemin est au milieu de l'identifiant : « {appareil}|\Device\…\a.exe%b{…} ».
fn chemin_de_session(session: &str, disques: &[(String, String)]) -> Option<String> {
    let (_, suite) = session.split_once('|')?;
    avec_lettre(suite.rsplit_once("%b").map_or(suite, |(avant, _)| avant), disques)
}

pub fn chemin_du_programme(numero: u32) -> Option<String> {
    unsafe {
        let programme = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, numero).ok()?;
        let mut tampon = [0u16; 1024];
        let mut taille = tampon.len() as u32;
        let lu = QueryFullProcessImageNameW(programme, PROCESS_NAME_WIN32, PWSTR(tampon.as_mut_ptr()), &mut taille);
        let _ = CloseHandle(programme);
        lu.ok()?;
        Some(String::from_utf16_lossy(&tampon[..taille as usize]))
    }
}

// ---------------------------------------------------------------------------
// Logiciels fermés
// ---------------------------------------------------------------------------

/// Là où Windows garde l'appareil de chaque logiciel.
const CLE: PCWSTR = w!(r"Software\Microsoft\Multimedia\Audio\DefaultEndpoint");

struct Cle(HKEY);

impl Cle {
    fn ouvrir(parent: HKEY, nom: PCWSTR, droits: REG_SAM_FLAGS) -> Option<Cle> {
        let mut cle = HKEY::default();
        (unsafe { RegOpenKeyExW(parent, nom, None, droits, &mut cle) } == ERROR_SUCCESS).then_some(Cle(cle))
    }

    fn noms(&self, valeurs: bool) -> Vec<String> {
        let mut noms = Vec::new();
        for i in 0.. {
            let mut tampon = [0u16; 512];
            let mut n = tampon.len() as u32;
            let nom = PWSTR(tampon.as_mut_ptr());
            let r = unsafe {
                if valeurs {
                    RegEnumValueW(self.0, i, Some(nom), &mut n, None, None, None, None)
                } else {
                    RegEnumKeyExW(self.0, i, Some(nom), &mut n, None, None, None, None)
                }
            };
            if r != ERROR_SUCCESS {
                break;
            }
            noms.push(String::from_utf16_lossy(&tampon[..n as usize]));
        }
        noms
    }

    fn texte(&self, valeur: &str) -> Option<String> {
        let valeur = large(valeur);
        let mut tampon = [0u16; 2048];
        let mut taille = size_of_val(&tampon) as u32;
        let r = unsafe {
            let donnees = Some(tampon.as_mut_ptr().cast());
            RegGetValueW(self.0, None, PCWSTR(valeur.as_ptr()), RRF_RT_REG_SZ, None, donnees, Some(&mut taille))
        };
        (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&tampon[..taille as usize / 2]).trim_end_matches('\0').into())
    }
}

impl Drop for Cle {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Efface ce que Windows garde pour un logiciel fermé, seulement si c'est encore
/// ce que Nostos a posé. Faux si le logiciel n'a pas été trouvé.
pub fn oublier(pose: &Pose) -> bool {
    let Some(racine) = Cle::ouvrir(HKEY_CURRENT_USER, CLE, KEY_READ | KEY_WRITE) else { return false };
    let disques = disques();
    let mut trouve = false;
    for nom in racine.noms(false) {
        let nom = large(&nom);
        let Some(cle) = Cle::ouvrir(racine.0, PCWSTR(nom.as_ptr()), KEY_READ | KEY_WRITE) else { continue };
        let chemin = cle.texte("").and_then(|t| avec_lettre(&t, &disques));
        if !chemin.is_some_and(|c| c.to_lowercase() == pose.chemin.to_lowercase()) {
            continue;
        }
        trouve = true;
        for valeur in cle.noms(true) {
            let vise = cle.texte(&valeur).and_then(|t| identifiant(&t, pose.sens));
            if vise.as_deref() == Some(pose.id.as_str()) {
                // Chaque réglage a un compagnon, de même nom suivi de « _p ».
                for v in [large(&valeur), large(&format!("{valeur}_p"))] {
                    let _ = unsafe { RegDeleteValueW(cle.0, PCWSTR(v.as_ptr())) };
                }
            }
        }
        let vide = cle.noms(true).iter().all(|n| n.is_empty());
        drop(cle);
        if vide {
            let _ = unsafe { RegDeleteKeyW(racine.0, PCWSTR(nom.as_ptr())) };
        }
    }
    trouve
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemins_de_windows() {
        let d = [("C:".to_string(), r"\Device\HarddiskVolume1".to_string()), ("J:".into(), r"\Device\HarddiskVolume12".into())];
        let session = r"{0.0.0.00000000}.{a72b}|\Device\HarddiskVolume12\Jeux\a.exe%b{00000000-0000}";
        assert_eq!(chemin_de_session(session, &d).as_deref(), Some(r"J:\Jeux\a.exe"));
        assert_eq!(chemin_de_session("{0.0.0}.{a}|#%b{A9EF}", &d), None);
        assert_eq!(chemin_de_session("", &d), None);
    }

    #[test]
    fn identifiant_garde_par_windows() {
        let t = format!("{PREFIXE}{{0.0.0.00000000}}.{{49f5}}{SUFFIXE_SORTIE}");
        assert_eq!(identifiant(&t, Sens::Sortie).as_deref(), Some("{0.0.0.00000000}.{49f5}"));
        assert_eq!(identifiant(&t, Sens::Micro), None);
        assert_eq!(identifiant("", Sens::Sortie), None);
    }

    /// Joue du silence depuis ce programme, puis lui donne une autre sortie et la
    /// lui retire. Aucun autre logiciel n'est touché.
    #[test]
    #[ignore = "parle à l'audio du PC"]
    fn regle_reelle_sur_un_son_muet() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::time::Duration;
        use windows::Win32::Media::Audio::{AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, IAudioClient, IAudioRenderClient, eRender};
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let audio = crate::audio::Audio::ouvrir().unwrap();
        let e = audio.enumerateur();
        let vue = audio.vue().unwrap();
        let prevenu = Arc::new(AtomicU32::new(0));
        let mut oreilles = Oreilles::default();
        let compte = prevenu.clone();
        oreilles.suivre(e, &vue, move || {
            compte.fetch_add(1, Ordering::SeqCst);
        });
        let jouer = || unsafe {
            let sortie = e.GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap();
            let client: IAudioClient = sortie.Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None).unwrap();
            let rendu: IAudioRenderClient = client.GetService().unwrap();
            let n = client.GetBufferSize().unwrap();
            rendu.GetBuffer(n).unwrap();
            rendu.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).unwrap();
            client.Start().unwrap();
            (client, reprendre(sortie.GetId().unwrap()))
        };
        let moi = std::process::id();
        let garde = || usages(e, &vue).into_iter().find(|u| u.numero == moi && u.sens == Sens::Sortie).expect("son vu");

        let (_son, depart) = jouer();
        std::thread::sleep(Duration::from_millis(300));
        assert!(prevenu.load(Ordering::SeqCst) > 0, "prévenu du nouveau son");
        let avant = garde();
        assert_eq!(avant.actuel, None);
        assert_eq!(avant.chemin.to_lowercase(), std::env::current_exe().unwrap().display().to_string().to_lowercase());

        let autre = vue.sorties.iter().find(|a| a.id != depart).expect("une seconde sortie").id.clone();
        let pose = Pose { chemin: avant.chemin, sens: Sens::Sortie, id: autre.clone() };
        assert_eq!(poser(moi, &pose), Ok(()));
        assert_eq!(garde().actuel.as_ref(), Some(&autre));
        let suivant = jouer().1;
        assert_eq!(retirer(moi, Sens::Sortie), Ok(()));
        assert_eq!(suivant, autre, "le son suivant part sur la bonne sortie");
        assert_eq!(garde().actuel, None);
        assert_eq!(jouer().1, depart);
        assert!(pas_pret(poser(4, &pose).unwrap_err()));
    }
}
