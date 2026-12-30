# SPDX-License-Identifier: GPL-3.0-or-later
"""Old tunes, all in the public domain, to try key finding on: nobody made
them to suit a key profile. As (semitones over the tonic, beats)."""


def tune(text):
    """`0 4:2 -5:.5` is a beat of the tonic, two of its third, half a low fifth."""
    words = (word.partition(":") for word in text.split())
    return [(int(pitch), float(beats or 1)) for pitch, _, beats in words]


TUNES = {
    "Ode to Joy": ("major", tune("4 4 5 7 7 5 4 2 0 0 2 4 4:1.5 2:.5 2:2 4 4 5 7 7 5 4 2 0 0 2 4 2:1.5 0:.5 0:2")),
    "Twinkle": ("major", tune("0 0 7 7 9 9 7:2 5 5 4 4 2 2 0:2 7 7 5 5 4 4 2:2 0 0 7 7 9 9 7:2 5 5 4 4 2 2 0:2")),
    "Frère Jacques": ("major", tune("0 2 4 0 0 2 4 0 4 5 7:2 4 5 7:2 7:.5 9:.5 7:.5 5:.5 4 0 7:.5 9:.5 7:.5 5:.5 4 0 0 -5 0:2 0 -5 0:2")),
    "Joy to the World": ("major", tune("12:2 11:1.5 9:.5 7:3 5 4:2 2:2 0:3 7 9:3 9 11:3 11 12:3")),
    "God Rest Ye Merry": ("minor", tune("0 0 7 7 5 3 2 0 -2 0 2 3 5 7:3 0 0 7 7 5 3 2 0 -2 0 2 3 5 7:3 7 8 5 7 8 10 12 7 5 3 0 2 3 5:2 3 5 7:2 8 7 7 5 3 2 0:3")),
    "Coventry Carol": ("harmonic-minor", tune("0 0 -1 0:2 3 2:2 0 -1:3 0 2 3 5 2:2 0:3 7 5 3 2:2 3 0:2 -1 0:3")),
    "Dark Eyes": ("harmonic-minor", tune("7:.5 8:.5 7:3 7:.5 8:.5 7:3 7:.5 8:.5 11:2 8 7:3 5:.5 7:.5 8:2 5 3:2 0 2:2 -1 0:3")),
    "Scarborough Fair": ("dorian", tune("0:2 0 7:2 7 2:1.5 3:.5 2 0:3 7 10 12:2 10 7 9 5 7:3 12 12 12 10:2 7 7 5 3 2 -2:3 0:2 7 5:2 3 2 0 -2 0:3")),
    "Drunken Sailor": ("dorian", tune("7 7:.5 7:.5 7 7:.5 7:.5 7 0 3 7 5 5:.5 5:.5 5 5:.5 5:.5 5 -2 2 5 7 7:.5 7:.5 7 7:.5 7:.5 7 9 10 12 10 7 5 2 0:2 0:2")),
    "Phrygian cadence": ("phrygian", tune("7:2 5 3 1:2 0:2 0 1 3 1 0:3 7 8 10 8 7 5 3 1:2 3 1 0:4 5 3 1 0:4")),
    "Third-tone hymn": ("phrygian", tune("0 3 5 3 7:2 8 7 5:2 7 8 7 5 3:2 5 3 1:2 0:2 -2 0 1 3 1:2 0:3")),
    "Hava Nagila": ("phrygian-dominant", tune("0:2 0:3 4:.5 1:.5 0 4 4 4:2 7:.5 5:.5 4 5 5 5:2 8:.5 7:.5 5 4:.5 5:.5 4 1 0:3 0:2 0:3 4:.5 1:.5 0 4 4 4:2 7:.5 5:.5 4 5 5 5:2 8:.5 7:.5 5 4 1 -2 0:4")),
    "Freygish nigun": ("phrygian-dominant", tune("7 8 7 5 4:2 5 4 1 0:2 -2 0 1 4 5 4 1 0:3 7 10 8 7 5 4 7 5 4 1 4:2 0 1 4 1 0:4")),
    "Amazing Grace": ("major-pentatonic", tune("-5 0:2 4:.5 0:.5 4:2 2 0:2 -3 -5:2 -5 0:2 4:.5 0:.5 4:2 2 7:5 4 7:2 4:.5 0:.5 4:2 2 0:2 -3 -5:2 -5 0:2 4:.5 0:.5 4:2 2 0:5")),
    "Auld Lang Syne": ("major-pentatonic", tune("-5 0:1.5 0:.5 0 4 2:1.5 0:.5 2 4 0:1.5 0:.5 4 7 9:3 9 7:1.5 4:.5 4 0 2:1.5 0:.5 2 4 0:1.5 -3:.5 -3 -5 0:3")),
    "Land of the Silver Birch": ("minor-pentatonic", tune("0 0 0:.5 7:.5 7 7 10 7:2 5 7 3 0 0 0:.5 7:.5 7 7 10 7 5 3 0:2 12 12 10 7 5 3 5 7:2 0 3 5 3 0:3")),
    "Wayfaring Stranger": ("minor-pentatonic", tune("0 5 7 7 5:.5 3:.5 5 3 0:3 0 5 7 7 10 7:3 7 10 12 12 10 7 5 3 5 7:3 0 5 7 5 3 0 -2 0:3")),
}  # fmt: skip
