"""Génère les images de Nostos : icône de l'appli et ses trois états près de
l'horloge (normal, en attente d'un appareil, mode forcé).

    python assets/logo/generer.py                  fichiers du logo choisi
    python assets/logo/generer.py --apercu DOSSIER planche des variantes

Recette commune des applis Venacity : carré arrondi plein cadre (rayon 22 %),
dégradé vertical d'une seule teinte, symbole blanc avec un seul élément plein.
Le symbole : le son (le point plein) et le chemin qui y ramène (la flèche).
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ICI = Path(__file__).resolve().parent
SURECHANTILLONNAGE = 8

TEINTES = {
    "vert": ((92, 214, 160), (18, 140, 104)),
    "corail": ((255, 150, 128), (222, 78, 72)),
    "turquoise": ((86, 214, 220), (10, 132, 150)),
}
GRIS = ((158, 164, 172), (98, 104, 114))
SYMBOLES = ("retour", "maison", "haut-parleur")
CHOIX = ("vert", "haut-parleur")


def fleche(d, u, bout, direction, taille, alpha):
    """Pointe de flèche : `bout` et `direction` (en degrés)."""
    a = math.radians(direction)
    x, y = bout
    dx, dy = math.cos(a), math.sin(a)
    points = [(x + dx * taille, y + dy * taille), (x - dy * taille, y + dx * taille), (x + dy * taille, y - dx * taille)]
    d.polygon([(px * u, py * u) for px, py in points], fill=(255, 255, 255, alpha))


def symbole(d, u, nom, petit):
    blanc = lambda a: (255, 255, 255, a)
    e = 104 if petit else 76
    if nom == "retour":
        # Boucle ouverte qui ramène au point : le son revient chez lui.
        r = 268
        cx, cy = 512, 520
        d.arc([(cx - r - e / 2) * u, (cy - r - e / 2) * u, (cx + r + e / 2) * u, (cy + r + e / 2) * u],
              start=-50, end=200, fill=blanc(150 if not petit else 185), width=round(e * u))
        a = math.radians(-50)
        fleche(d, u, (cx + r * math.cos(a) , cy + r * math.sin(a)), -50 - 90, 150 if not petit else 190, 150 if not petit else 185)
        p = 118 if not petit else 140
        d.ellipse([(cx - p) * u, (cy - p) * u, (cx + p) * u, (cy + p) * u], fill=blanc(255))
    elif nom == "maison":
        # Une maison (le chez-soi) et l'onde qui y entre.
        d.polygon([(x * u, y * u) for x, y in [(512, 210), (820, 470), (740, 470), (740, 790), (284, 790), (284, 470), (204, 470)]], fill=blanc(255))
        h = [(400, 90), (512, 170), (624, 90)]
        for x, demi in h:
            w = 44 if not petit else 56
            d.rounded_rectangle([(x - w / 2) * u, (600 - demi) * u, (x + w / 2) * u, (600 + demi) * u], radius=w / 2 * u, fill=(0, 0, 0, 0))
    else:
        # Haut-parleur, avec la flèche du retour à la place des ondes.
        d.polygon([(x * u, y * u) for x, y in [(190, 410), (320, 410), (500, 250), (500, 774), (320, 614), (190, 614)]], fill=blanc(255))
        r, cx, cy = 150, 600, 512
        d.arc([(cx - r - e / 2) * u, (cy - r - e / 2) * u, (cx + r + e / 2) * u, (cy + r + e / 2) * u], start=-90, end=90, fill=blanc(170), width=round(e * u))
        fleche(d, u, (600, cy + r), 180, 120 if not petit else 150, 170)


def icone(taille, teinte=CHOIX[0], nom=CHOIX[1], etat="normal"):
    haut, bas = GRIS if etat == "attente" else TEINTES[teinte]
    g = taille * SURECHANTILLONNAGE
    u = g / 1024
    petit = taille <= 32
    fond = Image.new("RGBA", (g, g))
    trace = ImageDraw.Draw(fond)
    for y in range(g):
        t = y / g
        trace.line([(0, y), (g, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(haut, bas)) + (255,))
    masque = Image.new("L", (g, g), 0)
    ImageDraw.Draw(masque).rounded_rectangle([0, 0, g - 1, g - 1], radius=round(g * 0.22), fill=255)
    image = Image.new("RGBA", (g, g), (0, 0, 0, 0))
    image.paste(fond, (0, 0), masque)
    calque = Image.new("RGBA", (g, g), (0, 0, 0, 0))
    symbole(ImageDraw.Draw(calque), u, nom, petit)
    image = Image.alpha_composite(image, calque)
    if etat == "force":
        # Pastille du mode forcé, détachée du fond par un creux.
        r, c = (232, 780) if petit else (190, 810)
        creux = Image.new("L", (g, g), 255)
        ImageDraw.Draw(creux).ellipse([(c - r - 60) * u, (c - r - 60) * u, (c + r + 60) * u, (c + r + 60) * u], fill=0)
        vide = Image.new("RGBA", (g, g), (0, 0, 0, 0))
        image = Image.composite(image, vide, creux)
        ImageDraw.Draw(image).ellipse([(c - r) * u, (c - r) * u, (c + r) * u, (c + r) * u], fill=(255, 176, 60, 255))
    return image.resize((taille, taille), Image.LANCZOS)


def ico(chemin, etat):
    tailles = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [icone(t, etat=etat) for t in tailles]
    images[-1].save(chemin, sizes=[(t, t) for t in tailles], append_images=images[:-1])


def fichiers():
    icone(512).save(ICI / "nostos-512.png")
    icone(256).save(ICI / "nostos-256.png")
    ico(ICI / "nostos.ico", "normal")
    ico(ICI / "nostos-attente.ico", "attente")
    ico(ICI / "nostos-force.ico", "force")


def apercu(dossier):
    tailles = [128, 32, 20, 16]
    colonne = sum(tailles) + 16 * len(tailles) + 24
    cas = [(t, "normal") for t in TEINTES] + [(CHOIX[0], "attente"), (CHOIX[0], "force")]
    planche = Image.new("RGBA", (len(SYMBOLES) * colonne + 24, len(cas) * 152 + 24), (32, 32, 36, 255))
    for j, s in enumerate(SYMBOLES):
        for i, (teinte, etat) in enumerate(cas):
            x = 24 + j * colonne
            for t in tailles:
                planche.alpha_composite(icone(t, teinte, s, etat), (x, 24 + i * 152 + (128 - t) // 2))
                x += t + 16
    planche.save(Path(dossier) / "nostos-apercu.png")


if __name__ == "__main__":
    apercu(sys.argv[sys.argv.index("--apercu") + 1]) if "--apercu" in sys.argv else fichiers()
