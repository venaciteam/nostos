//! Petit journal (`journal.txt`, dans le dossier des réglages) : ce que Nostos a
//! remis en place, et les refus de Windows. Il reste sur le PC.

use std::io::Write;

use windows::Win32::System::SystemInformation::GetLocalTime;

const TAILLE_MAX: u64 = 256 * 1024;

pub fn noter(texte: impl AsRef<str>) {
    let dossier = crate::profils::dossier();
    let fichier = dossier.join("journal.txt");
    if std::fs::metadata(&fichier).is_ok_and(|m| m.len() > TAILLE_MAX) {
        let _ = std::fs::rename(&fichier, dossier.join("journal-ancien.txt"));
    }
    let _ = std::fs::create_dir_all(&dossier);
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&fichier) else { return };
    let t = unsafe { GetLocalTime() };
    let _ = writeln!(
        f,
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}  {}",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        t.wMilliseconds,
        texte.as_ref()
    );
}
