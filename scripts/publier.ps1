# Fabrique Nostos sur ce PC et publie la version sur GitHub (installateur Velopack et paquets de mise à jour).
# Nostos n'existe que pour Windows : le PC publie seul.
#
#   .\scripts\publier.ps1             fabrique origin/main et publie la version de Cargo.toml
#   .\scripts\publier.ps1 -Essai      fabrique tout et copie les fichiers, sans rien envoyer
#                                     (tant que le dépôt GitHub n'existe pas : dernier commit local)
#
# Avant : commit de version sur main (Cargo.toml, Cargo.lock, notes\vX.Y.Z.md), push. Le script pose ensuite
# l'étiquette vX.Y.Z sur origin/main et publie.
#
# Prérequis : Rust, Visual Studio Build Tools (C++), .NET 8 (pour vpk), gh.
# La fabrication se fait dans une copie propre, hors du dépôt : $env:NOSTOS_BUILD_DIR s'il existe, sinon
# $env:VENACITY_BUILD\nostos, sinon %LOCALAPPDATA%\venacity-build\nostos.
# Fichiers produits : sorties\nostos-<version>\, à côté de la copie propre.
param([switch]$Essai)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.dotnet\tools;$env:PATH"
$vpkVersion = '1.2.161'           # même version que la bibliothèque velopack (Cargo.lock)
$Versions = 'venaciteam/nostos'   # même adresse que DEPOT dans src/maj.rs ; doit être public
$packId = 'NostosApp'             # dossier d'installation %LOCALAPPDATA%\NostosApp ; les réglages sont dans %APPDATA%\Nostos
function Etape($t) { Write-Host "`n[*] $t" -ForegroundColor Cyan }
function Alerte($t) { Write-Host "    !! $t" -ForegroundColor Yellow }
function Arreter($t) { Write-Host "`n[!] $t" -ForegroundColor Red; exit 1 }
function Verifier($quoi) { if ($LASTEXITCODE -ne 0) { Arreter "$quoi a échoué (code $LASTEXITCODE)" } }

$Depot = Split-Path -Parent $PSScriptRoot
# Aussi lue dans les réglages de l'utilisateur : un programme ouvert avant qu'elle soit posée ne l'a pas.
$Racine = if ($env:VENACITY_BUILD) { $env:VENACITY_BUILD } else { [Environment]::GetEnvironmentVariable("VENACITY_BUILD", "User") }
if (-not $Racine) { $Racine = Join-Path $env:LOCALAPPDATA "venacity-build" }
$Cible = if ($env:NOSTOS_BUILD_DIR) { $env:NOSTOS_BUILD_DIR } else { Join-Path $Racine "nostos" }

Etape "Outils"
foreach ($c in "git", "gh", "cargo", "dotnet") {
    if (-not (Get-Command $c -ErrorAction SilentlyContinue)) { Arreter "$c introuvable (prérequis : Rust, Build Tools C++, .NET 8, gh)." }
}
if (-not $Essai) {
    $vis = gh repo view $Versions --json visibility --jq .visibility
    if ($vis -ne 'PUBLIC') { Arreter "$Versions est introuvable ou n'est pas public : Nostos ne pourrait pas y lire ses mises à jour." }
}

Etape "État du dépôt ($Depot)"
$enLigne = @(git -C $Depot remote) -contains 'origin'
if (-not $enLigne -and -not $Essai) { Arreter "le dépôt n'est pas encore sur GitHub." }
$probleme = @()
if (git -C $Depot status --porcelain) { $probleme += "modifications non commitées dans le dépôt local" }
if ($enLigne) {
    git -C $Depot fetch -q origin --tags; Verifier "git fetch"
    $Commit = git -C $Depot rev-parse origin/main; Verifier "git rev-parse"
    if ([int](git -C $Depot rev-list --count "origin/main..main") -gt 0) { $probleme += "main a des commits non poussés" }
} else {
    $Commit = git -C $Depot rev-parse HEAD; Verifier "git rev-parse"
}
if ($probleme) {
    $texte = $probleme -join " ; "
    if ($Essai) { Alerte "$texte (ignoré en essai)" } else { Arreter "$texte. Pousser d'abord : la version publiée est origin/main." }
}
Write-Host "    commit fabriqué : $(git -C $Depot log -1 --format='%h %s' $Commit)"

Etape "Copie propre dans $Cible"
if (-not (Test-Path (Join-Path $Cible ".git"))) {
    New-Item -ItemType Directory -Force (Split-Path $Cible) | Out-Null
    git clone -q --no-checkout -c core.autocrlf=false $Depot $Cible; Verifier "git clone"
}
git -C $Cible fetch -q $Depot $Commit; Verifier "git fetch (copie)"
git -C $Cible checkout -q --force --detach $Commit; Verifier "git checkout"
git -C $Cible clean -q -ffdx -e target; Verifier "git clean"
Set-Location $Cible
$env:CARGO_TARGET_DIR = Join-Path $Cible "target"

Etape "Version"
$Version = ((cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages | Where-Object name -eq 'nostos').version
$Etiquette = "v$Version"
$Notes = "notes\$Etiquette.md"
Write-Host "    $Etiquette, notes : $(Test-Path $Notes)"
if (-not $Essai -and -not (Test-Path $Notes)) { Arreter "notes de version manquantes : $Notes" }

Etape "Vérifications"
cargo clippy --all-targets --locked -- -D warnings; Verifier "clippy"
cargo test --locked; Verifier "tests"

Etape "Compilation"
# Sans la fonction « essai-maj » : elle laisserait choisir une autre source de mises à jour.
cargo build --release --locked; Verifier "compilation"

Etape "Installateur Velopack"
if (-not (dotnet tool list -g | Select-String -Pattern "^vpk\s+$([regex]::Escape($vpkVersion))\b")) {
    dotnet tool update -g vpk --version $vpkVersion; Verifier "installation de vpk"
}
$dist = 'target\dist'; $releases = 'target\releases'
foreach ($d in $dist, $releases) {
    if (Test-Path $d) { Remove-Item -Recurse -Force $d }
    New-Item -ItemType Directory -Force $d | Out-Null
}
Copy-Item target\release\nostos.exe $dist
if (-not $Essai) {
    # Paquets de mise à jour partielle : télécharger la version précédente (la première n'en a pas).
    $precedente = @(gh release list --repo $Versions --exclude-drafts --limit 1 --json tagName | ConvertFrom-Json)
    Verifier "lecture des publications précédentes"
    if ($precedente.Count -gt 0) {
        vpk download github --repoUrl "https://github.com/$Versions" --token (gh auth token) --outputDir $releases
        Verifier "téléchargement de la version précédente"
    }
}
$notesVersion = @(); if (Test-Path $Notes) { $notesVersion += '--releaseNotes', $Notes }
vpk pack --packId $packId --packVersion $Version --packDir $dist --mainExe nostos.exe --packTitle Nostos `
    --packAuthors Venacity --icon assets\logo\nostos.ico --runtime win10.0.19041-x64 @notesVersion --outputDir $releases
Verifier "vpk pack"

$Sortie = Join-Path (Split-Path $Cible) "sorties\nostos-$Version"
if (Test-Path $Sortie) { Remove-Item -Recurse -Force $Sortie }
New-Item -ItemType Directory -Force $Sortie | Out-Null
Copy-Item "$releases\$packId-win-Setup.exe" "$Sortie\Nostos-Setup.exe"
Get-ChildItem $Sortie | ForEach-Object { Write-Host ("    {0}  {1:N1} Mo" -f $_.Name, ($_.Length / 1MB)) }

if ($Essai) { Write-Host "`nEssai terminé, rien n'est envoyé : $Sortie" -ForegroundColor Green; exit 0 }

Etape "Publication $Etiquette sur $Versions"
git -C $Depot rev-parse -q --verify "refs/tags/$Etiquette" | Out-Null
if ($LASTEXITCODE -ne 0) { git -C $Depot tag $Etiquette $Commit; Verifier "git tag" }
if ((git -C $Depot rev-parse "$Etiquette^{commit}") -ne $Commit) { Arreter "l'étiquette $Etiquette existe déjà sur un autre commit" }
git -C $Depot push origin "refs/tags/$Etiquette"; Verifier "git push de l'étiquette"
vpk upload github --repoUrl "https://github.com/$Versions" --token (gh auth token) `
    --outputDir $releases --tag $Etiquette --releaseName "Nostos $Version" --publish
Verifier "vpk upload"
# Installateur sous le nom fixe du README. La mise à jour automatique n'utilise que les paquets (.nupkg) et
# releases.win.json, qui gardent leur nom.
gh release upload $Etiquette "$Sortie\Nostos-Setup.exe" --repo $Versions --clobber; Verifier "envoi de Nostos-Setup.exe"
$fichiers = (gh release view $Etiquette --repo $Versions --json assets | ConvertFrom-Json).assets.name
foreach ($f in "$packId-win-Setup.exe", "$packId-win-Portable.zip") {
    if ($fichiers -contains $f) { gh release delete-asset $Etiquette $f --repo $Versions --yes; Verifier "suppression de $f" }
}
gh release edit $Etiquette --latest --repo $Versions; Verifier "désignation de la dernière version"
Write-Host "`nPubliée : https://github.com/$Versions/releases/tag/$Etiquette" -ForegroundColor Green
