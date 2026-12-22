"""Génère les images de Nostos : icône de l'appli et ses trois états près de
l'horloge (normal, en attente d'un appareil, mode forcé).

    python assets/logo/generer.py                  fichiers du logo choisi
    python assets/logo/generer.py --apercu DOSSIER [IMAGES VOISINES…]

Recette commune des applis Venacity : carré arrondi plein cadre (rayon 22 %),
dégradé vertical d'une seule teinte, symbole blanc avec un seul élément plein.
Le symbole : le son (le point plein) et le chemin qui y ramène (la flèche).
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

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
    points = [(x + dx * taille * 1.35, y + dy * taille * 1.35), (x - dy * taille, y + dx * taille), (x + dy * taille, y - dx * taille)]
    d.polygon([(px * u, py * u) for px, py in points], fill=(255, 255, 255, alpha))


def symbole(d, u, nom, petit):
    blanc = lambda a: (255, 255, 255, a)
    e = 104 if petit else 76
    if nom == "retour":
        # Boucle ouverte qui ramène au point : le son revient chez lui.
        r, alpha = 262, (185 if petit else 160)
        cx, cy = 512, 528
        d.arc([(cx - r - e / 2) * u, (cy - r - e / 2) * u, (cx + r + e / 2) * u, (cy + r + e / 2) * u],
              start=-24, end=232, fill=blanc(alpha), width=round(e * u))
        a = math.radians(-22)
        fleche(d, u, (cx + r * math.cos(a), cy + r * math.sin(a) + 4), -116, 185 if petit else 150, alpha)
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
        # Haut-parleur, et la flèche qui y ramène le son. Un vide les sépare :
        # collés, ils ne se distinguent plus en petit.
        if petit:
            corps = [(64, 404), (166, 404), (340, 232), (340, 792), (166, 620), (64, 620)]
            x0, x1, haut, bas, trait, pointe, alpha = 652, 722, 336, 688, 112, 158, 255
        else:
            corps = [(158, 412), (276, 412), (446, 258), (446, 766), (276, 612), (158, 612)]
            x0, x1, haut, bas, trait, pointe, alpha = 640, 716, 366, 658, 78, 122, 235
        d.polygon([(x * u, y * u) for x, y in corps], fill=blanc(255))
        r, cy = (bas - haut) / 2, (haut + bas) / 2
        t = trait / 2
        depart = 500 if petit else 566
        d.rectangle([depart * u, (haut - t) * u, x1 * u, (haut + t) * u], fill=blanc(alpha))
        d.arc([(x1 - r - t) * u, (haut - t) * u, (x1 + r + t) * u, (bas + t) * u], start=-90, end=90, fill=blanc(alpha), width=round(trait * u))
        d.rectangle([x0 * u, (bas - t) * u, x1 * u, (bas + t) * u], fill=blanc(alpha))
        fleche(d, u, (x0 + 6, bas), 180, pointe, alpha)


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
        # Pastille du mode forcé, détachée du fond par un creux. En haut : la
        # pointe de la flèche, en bas, reste visible.
        r, c = (200, 824) if petit else (168, 844)
        h = 1024 - c
        creux = Image.new("L", (g, g), 255)
        ImageDraw.Draw(creux).ellipse([(c - r - 56) * u, (h - r - 56) * u, (c + r + 56) * u, (h + r + 56) * u], fill=0)
        vide = Image.new("RGBA", (g, g), (0, 0, 0, 0))
        image = Image.composite(image, vide, creux)
        ImageDraw.Draw(image).ellipse([(c - r) * u, (h - r) * u, (c + r) * u, (h + r) * u], fill=(255, 176, 60, 255))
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


def apercu(dossier, voisines=()):
    """Planche : chaque symbole dans chaque teinte, en grand et aux tailles de
    la barre des tâches, puis les trois états, puis les applis voisines."""
    police = lambda t: ImageFont.truetype("segoeui.ttf", t)
    noms = {"retour": "A  La boucle du retour", "maison": "B  La maison du son", "haut-parleur": "C  Le haut-parleur et le retour"}
    marge, cellule, gauche = 36, 400, 150
    large = gauche + cellule * len(SYMBOLES) + marge
    haut = 90 + 170 * len(TEINTES) + 70 + 110 + 70 + 150
    planche = Image.new("RGBA", (large, haut), (28, 28, 32, 255))
    d = ImageDraw.Draw(planche)
    for j, s in enumerate(SYMBOLES):
        x0 = gauche + j * cellule
        d.text((x0, 32), noms[s], font=police(22), fill=(240, 240, 240, 255))
        for i, teinte in enumerate(TEINTES):
            y0 = 90 + i * 170
            if j == 0:
                d.text((marge, y0 + 48), f"{i + 1}  {teinte}", font=police(20), fill=(200, 200, 205, 255))
            planche.alpha_composite(icone(128, teinte, s), (x0, y0))
            x = x0 + 156
            for t in (48, 32, 24, 16):
                planche.alpha_composite(icone(t, teinte, s), (x, y0 + 64 - t // 2))
                x += t + 18
        y0 = 90 + 170 * len(TEINTES) + 50
        if j == 0:
            d.text((marge, y0 - 36), "Près de l'horloge : normal, en attente d'un appareil, mode forcé", font=police(18), fill=(200, 200, 205, 255))
        for k, etat in enumerate(("normal", "attente", "force")):
            planche.alpha_composite(icone(64, CHOIX[0], s, etat), (x0 + k * 112, y0 + 8))
            planche.alpha_composite(icone(20, CHOIX[0], s, etat), (x0 + k * 112 + 72, y0 + 30))
    y0 = 90 + 170 * len(TEINTES) + 70 + 110 + 50
    d.text((marge, y0 - 20), "À côté des applis existantes", font=police(18), fill=(200, 200, 205, 255))
    images = [Image.open(v).convert("RGBA").resize((96, 96), Image.LANCZOS) for v in voisines]
    images += [icone(96, CHOIX[0], s) for s in SYMBOLES]
    for k, image in enumerate(images):
        planche.alpha_composite(image, (gauche + k * 124 + (40 if k >= len(voisines) else 0), y0 + 20))
    planche.save(Path(dossier) / "nostos-icones.png")


if __name__ == "__main__":
    if "--apercu" in sys.argv:
        i = sys.argv.index("--apercu")
        apercu(sys.argv[i + 1], sys.argv[i + 2 :])
    else:
        fichiers()
