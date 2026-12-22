# Fonts

Cut from the open fonts on [Google Fonts](https://github.com/google/fonts/tree/main/ofl), each under the SIL Open
Font License in the `-OFL.txt` file of the same name:

| Files | From | Cut |
|---|---|---|
| `GoogleSans-*` | Google Sans | `opsz` 17, `GRAD` 0 |
| `GoogleSansRounded-*` | Google Sans Flex | `ROND` 100 (round ends), `opsz` 16, `wdth` 100 |
| `PixelifySans-*` | Pixelify Sans | |

Regular (400), semibold (600) and bold (700) of each, as plain static fonts with only the Latin, Greek and
Cyrillic letters they have, and no hinting. Other scripts come from the system's fonts. `ui/typeface.rs` loads them.
